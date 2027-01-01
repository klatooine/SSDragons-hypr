//! Draws the animated scene of a theme on the graphics card. The same code serves
//! the screensaver and the animated wallpaper.

use std::{borrow::Cow, fs, path::Path};

use bytemuck::{Pod, Zeroable};
use drg_core::{Failure, Res, settings::Prefs, theme::Theme, wallpapers};
use wgpu::util::DeviceExt;

const COMMON: &str = include_str!("common.wgsl");

/// What has to be read from disk. It does not touch the graphics card, so any thread will do.
pub struct Material {
    code: String,
    base: image::RgbaImage,
    mask: image::RgbaImage,
}

impl Material {
    /// `None` if the theme has no scene.
    pub fn of(theme: &Theme) -> Res<Option<Self>> {
        let Some(e) = &theme.scene else { return Ok(None) };
        let keywords = |name: &str| {
            theme.dirs.iter().map(|c| c.join(name)).find(|r| r.is_file()).ok_or_else(|| Failure(format!("{}: {name} is missing", theme.id)))
        };
        let code = keywords("scene/scene.wgsl")?;
        let code = fs::read_to_string(&code).map_err(|e| Failure(format!("{}: {e}", code.display())))?;
        Ok(Some(Self { code, base: picture(&keywords(&e.base)?)?, mask: picture(&keywords(&e.mask)?)? }))
    }
}

const STILL: &str = "
fn scene(p: vec2f, px: vec2f) -> vec3f {
    return textureSampleBias(tx_base, samp, framing(p, 1., 0.), -.6).rgb + mask(p).rgb * 0.;
}";

/// Any picture, brought to life: it comes and goes very slowly, with some light over it
/// and dust in the air.
const DRIFTING: &str = "
fn dust(p: vec2f, k: f32, speed: f32) -> f32 {
    let q = vec2f(p.x * d.size.x / d.size.y, p.y) * k + vec2f(sin(d.t * .07 + k) * .4, d.t * speed);
    let cell = floor(q);
    let h = hash2(cell + k * 7.);
    let at = vec2f(h, hash2(cell + 31. + k)) * .7 + .15;
    let r = distance(fract(q), at) * d.size.y / k;
    let shine = .5 + .5 * sin(d.t * (.4 + h) + h * 40.);
    return step(.62, h) * shine * smoothstep(d.size.y * .0024, 0., r);
}
fn scene(p: vec2f, px: vec2f) -> vec3f {
    let breath = 1.09 + .05 * sin(d.t * .06 + d.seed * 6.);
    let uv = framing(p, breath, .016);
    var c = base(uv) * (.93 + .07 * sin(d.t * .11));
    // A light that crosses it, only where there was some.
    let ray = smoothstep(.35, 0., abs(p.x + p.y * .35 - 1.7 * fract(d.t * .018 + d.seed) + .15));
    c += c * ray * .22;
    let around = textureSampleLevel(tx_base, samp, uv, 4.).rgb;
    c += (around * .8 + .12) * (dust(p, 9., .05) + dust(p, 16., .08) * .6) + mask(p).rgb * 0.;
    let far = length((p - .5) * vec2f(1.05, 1.));
    return c * (1. - .45 * smoothstep(.4, .85, far));
}";

/// Whether its scene is made of the wallpaper in view.
pub fn follows_picture(theme: &Theme) -> bool {
    theme.from_wallpaper || theme.scene.is_none()
}

impl Material {
    /// What the screensaver plays with these settings. A theme without a scene of its own gets
    /// its wallpaper brought to life.
    pub fn now(theme: &Theme, prefs: &Prefs) -> Res<Option<Self>> {
        match wallpapers::current(theme, prefs).filter(|_| follows_picture(theme)) {
            Some(w) => Ok(Some(Self { code: DRIFTING.into(), ..Self::still(&w.path)? })),
            None => Self::of(theme),
        }
    }

    /// Whether each frame is different from the last one.
    pub fn moves(&self) -> bool {
        self.code != STILL
    }

    /// A normal wallpaper, without motion.
    pub fn still(path: &Path) -> Res<Self> {
        Ok(Self { code: STILL.into(), base: picture(path)?, mask: image::RgbaImage::new(1, 1) })
    }
}

fn picture(path: &Path) -> Res<image::RgbaImage> {
    let bad = |e: String| Failure(format!("{}: {e}", path.display()));
    let mut reader = image::ImageReader::open(path).and_then(image::ImageReader::with_guessed_format).map_err(|e| bad(e.to_string()))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    let i = reader.decode().map_err(|e| bad(e.to_string()))?;
    // Many graphics cards do not take textures over 8192.
    let i = if i.width().max(i.height()) > 8192 { i.resize(8192, 8192, image::imageops::FilterType::Triangle) } else { i };
    Ok(i.into_rgba8())
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Data {
    size: [f32; 2],
    origin: [f32; 2],
    base: [f32; 2],
    t: f32,
    seed: f32,
    to_srgb: f32,
    opacity: f32,
    pad: [f32; 2],
}

/// One frame: which instant, where and how opaque.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    pub second: f32,
    pub seed: f32,
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub opacity: f32,
}

pub struct Scene {
    pipe: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    data: wgpu::Buffer,
    base: [f32; 2],
    to_srgb: f32,
}

impl Scene {
    pub fn new(gpu: &wgpu::Device, queue: &wgpu::Queue, kind: wgpu::TextureFormat, m: &Material) -> Self {
        let code = gpu.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene"),
            source: wgpu::ShaderSource::Wgsl(Cow::Owned(format!("{COMMON}\n{}", m.code))),
        });
        let pipe = gpu.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene"),
            layout: None,
            vertex: wgpu::VertexState { module: &code, entry_point: Some("vertex_main"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &code,
                entry_point: Some("fragment_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: kind, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview: None,
            cache: None,
        });
        let data = gpu.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene"),
            size: size_of::<Data>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let base = texture(gpu, queue, &m.base, wgpu::TextureFormat::Rgba8UnormSrgb, 5);
        let mask = texture(gpu, queue, &m.mask, wgpu::TextureFormat::Rgba8Unorm, 1);
        let samp = gpu.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = gpu.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: data.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&base) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&mask) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&samp) },
            ],
        });
        let (width, height) = m.base.dimensions();
        Self { pipe, group, data, base: [width as f32, height as f32], to_srgb: if kind.is_srgb() { 0.0 } else { 1.0 } }
    }

    pub fn prepare(&self, queue: &wgpu::Queue, f: &Moment) {
        let d = Data { size: f.size, origin: f.origin, base: self.base, t: f.second, seed: f.seed, to_srgb: self.to_srgb, opacity: f.opacity, pad: [0.0; 2] };
        queue.write_buffer(&self.data, 0, bytemuck::bytes_of(&d));
    }

    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Uploads the picture with smaller and smaller versions, which the scenes use
/// to know how much light there is around a point.
fn texture(gpu: &wgpu::Device, queue: &wgpu::Queue, picture: &image::RgbaImage, kind: wgpu::TextureFormat, levels: u32) -> wgpu::TextureView {
    let (width, height) = picture.dimensions();
    let levels = levels.min(width.min(height).ilog2() + 1);
    let mut bytes = picture.as_raw().clone();
    let mut small = Cow::Borrowed(picture);
    for _ in 1..levels {
        let (w, h) = small.dimensions();
        small = Cow::Owned(image::imageops::thumbnail(small.as_ref(), (w / 2).max(1), (h / 2).max(1)));
        bytes.extend_from_slice(small.as_raw());
    }
    gpu.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("scene"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: kind,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &bytes,
    )
    .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    /// The themes of other people cannot bring a scene.
    #[test]
    fn without_a_scene_the_wallpaper_moves() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/space");
        let text = fs::read_to_string(dir.join("theme.toml")).unwrap();
        let theme = Theme { dirs: vec![dir], scene: None, ..Theme::parse(&text).unwrap() };
        let m = Material::now(&theme, &Prefs::default()).unwrap().unwrap();
        assert!(m.moves() && m.code == DRIFTING);
    }

    /// A scene with a mistake would leave the screen black: this finds it without a graphics card.
    #[test]
    fn every_scene_compiles() {
        let themes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let mut scenes = vec![("still".to_owned(), STILL.to_owned()), ("drifting".to_owned(), DRIFTING.to_owned())];
        for t in fs::read_dir(themes).unwrap().flatten() {
            if let Ok(code) = fs::read_to_string(t.path().join("scene/scene.wgsl")) {
                scenes.push((t.file_name().to_string_lossy().into_owned(), code));
            }
        }
        assert!(scenes.len() >= 7);
        for (name, code) in scenes {
            let code = format!("{COMMON}\n{code}");
            let module = wgsl::parse_str(&code).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&code)));
            Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&code)));
        }
    }
}

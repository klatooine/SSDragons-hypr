//! How long the graphics card takes with each frame of a scene, without a screen. Compare it
//! before and after touching a shader, with nothing else drawing:
//! cost <theme> <width> <height> <frames>
use std::time::Instant;

use scenes::{Scene, Moment, Material};
use drg_core::{paths::Paths, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize| a[i].parse::<f32>();
    let (width, height, count) = (n(2)? as u32, n(3)? as u32, n(4)? as u32);
    let (themes, _) = theme::all(&Paths::from_env()?)?;
    let theme = themes.iter().find(|t| t.id == a[1]).ok_or("there is no such theme")?;
    let material = Material::of(theme)?.ok_or("that theme has no scene")?;

    let wgpu = wgpu::Instance::default();
    let adapter = pollster::block_on(wgpu.request_adapter(&Default::default()))?;
    let (gpu, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let kind = wgpu::TextureFormat::Rgba8UnormSrgb;
    let scene = Scene::new(&gpu, &queue, kind, &material);
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let target = gpu.create_texture(&wgpu::TextureDescriptor {
        label: None, size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: kind,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut took = Vec::new();
    for i in 0..count {
        // Spread over a minute: some scenes have moments that cost more than others.
        let second = i as f32 * 60.0 / count as f32;
        scene.prepare(&queue, &Moment { second, seed: 0.37, origin: [0.0; 2], size: [width as f32, height as f32], opacity: 1.0 });
        let start = Instant::now();
        let mut command = gpu.create_command_encoder(&Default::default());
        {
            let mut p = command.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: Default::default() })],
                ..Default::default()
            });
            scene.paint(&mut p);
        }
        queue.submit([command.finish()]);
        gpu.poll(wgpu::PollType::wait_indefinitely())?;
        took.push(start.elapsed().as_secs_f32() * 1000.0);
    }
    took.sort_by(f32::total_cmp);
    println!("{:<14} {:6.2} ms, the slowest {:6.2} ms", a[1], took[took.len() / 2], took[took.len() - 1]);
    Ok(())
}

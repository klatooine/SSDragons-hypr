//! Draws a scene without a screen and writes the raw frames (rgba).
//! record <theme> <width> <height> <fps> <from> <count> > frames.rgba
use std::io::Write;

use scenes::{Scene, Moment, Material};
use drg_core::{paths::Paths, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize| a[i].parse::<f32>();
    let (width, height, fps, from, count) = (n(2)? as u32, n(3)? as u32, n(4)?, n(5)?, n(6)? as u32);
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
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let cells = (width * 4).next_multiple_of(256);
    let copied = gpu.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: u64::from(cells * height), usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false,
    });
    let mut output = std::io::stdout().lock();
    for i in 0..count {
        scene.prepare(&queue, &Moment { second: from + i as f32 / fps, seed: 0.37, origin: [0.0; 2], size: [width as f32, height as f32], opacity: 1.0 });
        let mut command = gpu.create_command_encoder(&Default::default());
        {
            let mut p = command.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: Default::default() })],
                ..Default::default()
            });
            scene.paint(&mut p);
        }
        command.copy_texture_to_buffer(target.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &copied, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(cells), rows_per_image: None } }, size);
        queue.submit([command.finish()]);
        copied.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("the frame could not be read"));
        gpu.poll(wgpu::PollType::wait_indefinitely())?;
        for line in copied.slice(..).get_mapped_range().chunks(cells as usize) {
            output.write_all(&line[..width as usize * 4])?;
        }
        copied.unmap();
    }
    Ok(())
}

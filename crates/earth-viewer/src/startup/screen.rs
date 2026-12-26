use std::time::Duration;

use wgpu_text::glyph_brush::ab_glyph::FontArc;
use wgpu_text::{BrushBuilder, TextBrush};

use super::progress::Progress;
use crate::renderer::{
    Anchor, Gpu, Label, Panel, load_font, load_pass, panel_instances, panel_pipeline, sections,
};

const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.0045,
    g: 0.0065,
    b: 0.0116,
    a: 1.0,
};
const BAR_WIDTH: f64 = 360.0;
const BAR_HEIGHT: f64 = 6.0;
const GLINT_WIDTH: f64 = 40.0;
const GLINT_SECONDS: f64 = 1.6;

pub struct Screen {
    panels: wgpu::RenderPipeline,
    text: TextBrush<FontArc>,
}

impl Screen {
    pub fn new(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
    ) -> Result<Self, String> {
        Ok(Self {
            panels: panel_pipeline(&gpu.device, format),
            text: BrushBuilder::using_font(load_font()?).build(&gpu.device, width, height, format),
        })
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        self.text
            .resize_view(width as f32, height as f32, &gpu.queue);
    }

    pub fn draw(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        size: (u32, u32),
        scale: f64,
        progress: &Progress,
        elapsed: Duration,
    ) -> Result<(), String> {
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        let bar_width = (BAR_WIDTH * scale).min(width * 0.8);
        let bar_height = BAR_HEIGHT * scale;
        let left = (width - bar_width) / 2.0;
        let top = height / 2.0 + 20.0 * scale;
        let filled = bar_width * progress.fraction();
        let bar = |from: f64, to: f64, color| Panel {
            area: [left + from, top, left + to, top + bar_height],
            color,
        };
        let glint = GLINT_WIDTH * scale;
        let turn = (elapsed.as_secs_f64() / GLINT_SECONDS).fract();
        let from = turn * (bar_width + glint) - glint;
        let panels = [
            bar(0.0, bar_width, [0.06, 0.08, 0.12, 1.0]),
            bar(0.0, filled, [0.18, 0.45, 0.80, 1.0]),
            bar(
                from.max(0.0),
                (from + glint).clamp(0.0, bar_width),
                [0.75, 0.85, 1.0, 0.35],
            ),
        ];
        let label = |text: &str, rise: f64, size: f64, color| Label {
            text: text.to_owned(),
            position: ((width / 2.0) as f32, (top + rise * scale) as f32),
            size: (size * scale) as f32,
            color,
            anchor: Anchor::BottomCenter,
        };
        let labels = [
            label("Terra", -42.0, 56.0, [0.85, 0.9, 1.0, 1.0]),
            label(progress.label(), 42.0, 17.0, [0.45, 0.52, 0.65, 1.0]),
        ];
        let instances = gpu.vertex_buffer(&panel_instances(&panels, width, height));
        self.text
            .queue(&gpu.device, &gpu.queue, labels.iter().flat_map(sections))
            .map_err(|error| format!("Falha ao desenhar textos: {error}"))?;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("loading background"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(BACKGROUND),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        {
            let mut pass = load_pass(&mut encoder, "loading", target);
            pass.set_pipeline(&self.panels);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..4, 0..panels.len() as u32);
            self.text.draw(&mut pass);
        }
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }
}

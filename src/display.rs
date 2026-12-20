use crate::{Gpu, Player, Quality, Renderer, render::Result};

/// Web and desktop use the same surface configuration, renderer and resize path.
pub struct Display {
    pub name: String,
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}
impl Display {
    pub async fn new(
        instance: &wgpu::Instance,
        surface: wgpu::Surface<'static>,
        w: u32,
        h: u32,
        quality: Quality,
    ) -> Result<Self> {
        let gpu = Gpu::new(instance, Some(&surface)).await?;
        let name = gpu.label();
        let config = gpu.surface_config(&surface, w, h)?;
        surface.configure(&gpu.device, &config);
        let renderer = Renderer::new(&gpu, config.format, quality)?;
        Ok(Self {
            name,
            gpu,
            surface,
            config,
            renderer,
        })
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 || (w == self.config.width && h == self.config.height) {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.gpu.device, &self.config);
    }

    pub fn render(&self, player: &Player) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(ok) => ok,
            Err(wgpu::SurfaceError::Timeout) => return Ok(()),
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(());
            }
            Err(e) => return Err(e.to_string()),
        };
        let view = frame.texture.create_view(&Default::default());
        self.renderer.present(
            &self.gpu,
            &view,
            self.config.width,
            self.config.height,
            player,
        );
        frame.present();
        Ok(())
    }
}

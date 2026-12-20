//! Small self-contained, versioned archive of the open assets in ASSETS.md.
//! Texture arrays keep instanced scene batches independent of material changes.
use crate::render::{Gpu, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use std::{collections::HashMap, io::Read};
use wgpu as g;

const ART: &[u8] = include_bytes!("../assets/avenue.rn2");
const LAYERS: u32 = 19;
#[cfg(any(test, feature = "authoring"))]
pub fn geometry() -> Result<Models> {
    let mut src = ART;
    assert_eq!(take(&mut src, 4), b"RN2\0");
    let maps = word(&mut src);
    let len = word(&mut src);
    for _ in 0..maps * 3 {
        let bytes = word(&mut src);
        take(&mut src, bytes);
    }
    Models::read(&mut src, len)
}
pub struct Maps {
    pub base: g::TextureView,
    pub normal: g::TextureView,
    pub transmission: g::TextureView,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Vertex {
    p: [f32; 3],
    n: [i8; 4],
    uv: [f32; 2],
}
impl Vertex {
    pub fn new(p: Vec3, n: Vec3, uv: Vec2) -> Self {
        let a = (n.normalize_or_zero() * 127.).round().as_ivec3();
        Self {
            p: p.to_array(),
            n: [a.x as i8, a.y as i8, a.z as i8, 0],
            uv: uv.to_array(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Shape {
    pub indices: std::ops::Range<u32>,
    pub center: Vec3,
    pub half_size: Vec3,
    pub radius: f32,
}
#[derive(Default)]
pub struct Models {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub shapes: Vec<Shape>,
    pub ids: HashMap<String, usize>,
}
impl Models {
    pub fn insert(&mut self, name: &str, vertices: Vec<Vertex>, indices: Vec<u32>) -> usize {
        let base = self.vertices.len() as u32;
        let start = self.indices.len() as u32;
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for v in &vertices {
            let p = Vec3::from_array(v.p);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        self.vertices.extend(vertices);
        self.indices.extend(indices.iter().map(|i| base + i));
        let id = self.shapes.len();
        self.shapes.push(Shape {
            indices: start..self.indices.len() as u32,
            center: (lo + hi) * 0.5,
            half_size: (hi - lo) * 0.5,
            radius: lo.distance(hi) * 0.5,
        });
        self.ids.insert(name.to_owned(), id);
        id
    }
    fn read(src: &mut &[u8], len: usize) -> Result<Self> {
        let mut data = Vec::new();
        flate2::read::ZlibDecoder::new(src)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        let mut src = data.as_slice();
        let mut models = Self::default();
        for _ in 0..len {
            let name = std::str::from_utf8(take(&mut src, 16))
                .map_err(|e| e.to_string())?
                .trim_end_matches('\0');
            let nv = word(&mut src);
            let ni = word(&mut src);
            let p = take(&mut src, 12 * nv);
            let n = take(&mut src, 3 * nv);
            let uv = take(&mut src, 8 * nv);
            let verts = (0..nv)
                .map(|i| Vertex {
                    p: bytemuck::pod_read_unaligned(&p[12 * i..12 * i + 12]),
                    n: [n[3 * i] as i8, n[3 * i + 1] as i8, n[3 * i + 2] as i8, 0],
                    uv: bytemuck::pod_read_unaligned(&uv[i * 8..i * 8 + 8]),
                })
                .collect();
            let indices = take(&mut src, ni * 2)
                .as_chunks::<2>()
                .0
                .iter()
                .map(|a| u16::from_le_bytes(*a) as u32)
                .collect();
            models.insert(name, verts, indices);
        }
        Ok(models)
    }
}
fn take<'a>(src: &mut &'a [u8], len: usize) -> &'a [u8] {
    let (part, rest) = src.split_at(len);
    *src = rest;
    part
}
fn word(src: &mut &[u8]) -> usize {
    u32::from_le_bytes(take(src, 4).try_into().unwrap()) as usize
}
fn decode(bytes: &[u8], size: u32) -> Result<image::DynamicImage> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    if img.width() == size {
        Ok(img)
    } else {
        Ok(img.resize_exact(size, size, image::imageops::FilterType::Triangle))
    }
}
fn fill(gpu: &Gpu, tex: &g::Texture, mut pixels: Vec<u8>, slot: u32, mask: bool) {
    let mut size = tex.width();
    for level in 0..tex.mip_level_count() {
        let end = (size * size * 4) as usize;
        gpu.queue.write_texture(
            g::TexelCopyTextureInfo {
                texture: tex,
                mip_level: level,
                origin: g::Origin3d {
                    x: 0,
                    y: 0,
                    z: slot,
                },
                aspect: g::TextureAspect::All,
            },
            &pixels[..end],
            g::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size),
                rows_per_image: None,
            },
            g::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
        let w = size as usize;
        // Box filtering in-place. Compensate for fine stems vanishing under alpha test.
        for y in 0..w / 2 {
            for x in 0..w / 2 {
                let a = (y * w + x) * 8;
                let b = a + 4 * w;
                let out = (y * w / 2 + x) * 4;
                for c in 0..4 {
                    let v = pixels[a + c] as u32
                        + pixels[a + c + 4] as u32
                        + pixels[b + c] as u32
                        + pixels[b + c + 4] as u32;
                    pixels[out + c] = if mask && c == 3 {
                        ((v * 72 / 256).min(255)) as u8
                    } else {
                        ((v + 2) / 4) as u8
                    };
                }
            }
        }
        size /= 2;
    }
}
pub fn load(gpu: &Gpu, small: bool) -> Result<(Models, Maps)> {
    let size: u32 = if small { 512 } else { 1024 };
    let mut src = ART;
    assert_eq!(take(&mut src, 4), b"RN2\0");
    assert_eq!(word(&mut src), LAYERS as usize);
    let len = word(&mut src);
    let array = |label| {
        gpu.device.create_texture(&g::TextureDescriptor {
            label: Some(label),
            size: g::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: LAYERS,
            },
            mip_level_count: size.ilog2() + 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: g::TextureFormat::Rgba8Unorm,
            usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    };
    let color = array("Surface color and height / alpha");
    let normal = array("Tangent normal XY and roughness");
    for slot in 0..LAYERS {
        let mut next = || {
            let len = word(&mut src);
            take(&mut src, len)
        };
        let mut a = decode(next(), size)?.into_rgba8();
        let n = decode(next(), size)?.into_rgba8();
        let h = next();
        if !h.is_empty() {
            let extra = decode(h, size)?.into_luma8();
            for (pix, value) in a.as_chunks_mut::<4>().0.iter_mut().zip(extra.as_raw()) {
                pix[3] = *value;
            }
        }
        fill(
            gpu,
            &color,
            a.into_raw(),
            slot,
            matches!(slot,6..=8|13|16..=18),
        );
        fill(gpu, &normal, n.into_raw(), slot, false);
    }
    // Separate from cutout opacity. An intact, backlit blade can glow
    // without making the pavement visible through it.
    let side = if small { 512 } else { 2 * size };
    let transmission = gpu.device.create_texture(&g::TextureDescriptor {
        label: Some("Backlit leaf colour"),
        size: g::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: side.ilog2() + 1,
        sample_count: 1,
        dimension: g::TextureDimension::D2,
        format: g::TextureFormat::Rgba8Unorm,
        usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let lit = decode(include_bytes!("../assets/transmission.jpg"), side)?.into_rgba8();
    fill(gpu, &transmission, lit.into_raw(), 0, false);
    Ok((
        Models::read(&mut src, len)?,
        Maps {
            base: color.create_view(&Default::default()),
            normal: normal.create_view(&Default::default()),
            transmission: transmission.create_view(&Default::default()),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_backlit_leaf_has_pigment_detail() {
        let atlas = image::load_from_memory(include_bytes!("../assets/transmission.jpg"))
            .unwrap()
            .into_rgb8();
        assert_eq!(atlas.dimensions(), (2048, 2048));
        for ty in 0..4 {
            for tx in 0..4 {
                let (mut lo, mut hi) = (255, 0);
                for y in (64..448).step_by(9) {
                    for x in (64..448).step_by(9) {
                        let rgb = atlas.get_pixel(512 * tx + x, 512 * ty + y);
                        lo = lo.min(rgb[1]);
                        hi = hi.max(rgb[1]);
                    }
                }
                assert!(hi - lo > 25, "Missing contrast in quadrant {tx},{ty}");
            }
        }
    }

    #[test]
    fn archive_integrity() {
        let models = geometry().unwrap();
        assert!(
            models
                .indices
                .iter()
                .all(|i| (*i as usize) < models.vertices.len())
        );
        for i in 0..16 {
            for j in 0..3 {
                let mesh = &models.shapes[models.ids[&format!("leaf{i}_{j}")]];
                assert!(mesh.radius > 0.4 && mesh.radius < 1.0);
            }
        }
    }
}

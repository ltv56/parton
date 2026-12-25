use std::cell::RefCell;

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_WRITE, D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
    D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED,
    D3D11_SAMPLER_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_DYNAMIC, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8_UNORM, DXGI_SAMPLE_DESC};
use windows_core::Result;

use super::Scene;
use super::tiles::{Tile, tiles};

/// The effect of an app on one device.
pub(super) struct Shader {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    soft: ID3D11PixelShader,
    pixel: ID3D11PixelShader,
    /// Fills in between the points of the soft layer.
    smooth: ID3D11SamplerState,
    layer: RefCell<Option<Layer>>,
    /// `PartonFrame` in `shader/src/before.hlsl`
    frame: Constants,
    params: RefCell<Constants>,
    tiles: RefCell<Option<Tiles>>,
}

/// The start of what `parton-shader` makes. The last byte goes up when the two have to change together.
const MAGIC: &[u8] = b"PARTON\x00\x01";

impl Shader {
    pub(super) fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        effect: &[u8],
    ) -> Result<Self> {
        let [vertex, soft, pixel] = programs(effect).ok_or(E_INVALIDARG)?;
        let smooth = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ..Default::default()
        };
        let (mut vertex_shader, mut soft_shader, mut pixel_shader) = (None, None, None);
        let mut sampler = None;
        // SAFETY: the programs come with their length, and `smooth` outlives the call. Direct3D checks them, and refuses what the
        // shader compiler did not make.
        unsafe {
            device.CreateVertexShader(vertex, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(soft, None, Some(&mut soft_shader))?;
            device.CreatePixelShader(pixel, None, Some(&mut pixel_shader))?;
            device.CreateSamplerState(&smooth, Some(&mut sampler))?;
        }
        Ok(Self {
            device: device.clone(),
            context: context.clone(),
            vertex: vertex_shader.expect("no error, so there is a shader"),
            soft: soft_shader.expect("no error, so there is a shader"),
            pixel: pixel_shader.expect("no error, so there is a shader"),
            smooth: sampler.expect("no error, so there is a sampler"),
            layer: RefCell::new(None),
            frame: Constants::new(device, 2)?,
            params: RefCell::new(Constants::new(device, 0)?),
            tiles: RefCell::new(None),
        })
    }

    /// Draws the tiles that the shapes reach. The rest of `view` becomes transparent.
    pub(super) fn run(&self, view: &ID3D11RenderTargetView, scene: Scene) -> Result<()> {
        let (device, context, params) = (&self.device, &self.context, scene.params);
        let scale = scene.dpi / 96.0;
        let tiles = tiles(scene.size, scale, scene.shapes);
        if tiles.is_empty() {
            // SAFETY: the colour outlives the call.
            unsafe { context.ClearRenderTargetView(view, &[0.0; 4]) };
            return Ok(());
        }
        if self.params.borrow().rows != params.len() {
            self.params.replace(Constants::new(device, params.len())?);
        }
        self.params.borrow().write(context, params);
        let buffers = [
            self.frame.buffer.clone(),
            self.params.borrow().buffer.clone(),
        ];
        let list = self.write_tiles(&tiles)?;
        let smooth = Some(self.smooth.clone());
        // Set again for every frame: Direct2D and showing the last frame change some of it.
        // SAFETY: Direct3D keeps what it uses alive, and copies the rest.
        unsafe {
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.vertex, None);
            context.VSSetConstantBuffers(0, Some(&buffers[..1]));
            context.VSSetShaderResources(0, Some(&[Some(list)]));
            context.PSSetConstantBuffers(0, Some(&buffers));
            context.PSSetSamplers(0, Some(&[smooth]));
        }

        let size = [scene.size.0 as f32, scene.size.1 as f32];
        let mut pass = Pass {
            size,
            step: 1.0,
            tiles: tiles.len() as u32,
            soft_size: size,
        };
        let mut soft_layer = None;
        if tiles.iter().any(|tile| tile.soft != 0) {
            let coarse = coarse(scale);
            let points = (scene.size.0.div_ceil(coarse), scene.size.1.div_ceil(coarse));
            let layer = self.layer(points)?;
            pass.soft_size = [(points.0 * coarse) as f32, (points.1 * coarse) as f32];
            let soft = Pass {
                size: pass.soft_size,
                step: coarse as f32,
                ..pass
            };
            self.draw(&soft, scene, &layer.view, &self.soft, None);
            soft_layer = Some(layer.seen);
        }
        self.draw(&pass, scene, view, &self.pixel, soft_layer);
        Ok(())
    }

    /// Draws all the tiles with one of the two pixel shaders.
    fn draw(
        &self,
        pass: &Pass,
        scene: Scene,
        view: &ID3D11RenderTargetView,
        shader: &ID3D11PixelShader,
        soft_layer: Option<ID3D11ShaderResourceView>,
    ) {
        let pixel = 96.0 / scene.dpi;
        let units = |[width, height]: [f32; 2]| [width * pixel, height * pixel];
        let [width, height] = units([scene.size.0 as f32, scene.size.1 as f32]);
        let ([a, b], [c, d]) = (units(pass.size), units(pass.soft_size));
        let port = D3D11_VIEWPORT {
            Width: pass.size[0] / pass.step,
            Height: pass.size[1] / pass.step,
            MaxDepth: 1.0,
            ..Default::default()
        };
        let context = &self.context;
        self.frame.write(
            context,
            &[[width, height, pixel, pass.step * pixel], [a, b, c, d]],
        );
        // SAFETY: Direct3D keeps what it uses alive, and copies the rest.
        unsafe {
            // First, so the layer is never read and written at the same time.
            context.PSSetShaderResources(0, Some(&[None]));
            context.OMSetRenderTargets(Some(&[Some(view.clone())]), None);
            context.PSSetShaderResources(0, Some(&[soft_layer]));
            context.ClearRenderTargetView(view, &[0.0; 4]);
            context.RSSetViewports(Some(&[port]));
            context.PSSetShader(shader, None);
            context.DrawInstanced(4, pass.tiles, 0, 0);
        }
    }

    fn layer(&self, points: (u32, u32)) -> Result<Layer> {
        let mut layer = self.layer.borrow_mut();
        if let Some(layer) = layer.as_ref().filter(|layer| layer.points == points) {
            return Ok(layer.clone());
        }
        // the old one goes first, so there are never two in memory
        *layer = None;
        Ok(layer.insert(Layer::new(&self.device, points)?).clone())
    }

    /// Returns the list as the shader sees it.
    fn write_tiles(&self, tiles: &[Tile]) -> Result<ID3D11ShaderResourceView> {
        let mut list = self.tiles.borrow_mut();
        let list = match &mut *list {
            Some(list) if list.room >= tiles.len() => list,
            // twice as much each time, so a growing frame does not need a new one every time
            list => list.insert(Tiles::new(&self.device, tiles.len().next_power_of_two())?),
        };
        list.write(&self.context, tiles)?;
        Ok(list.seen.clone())
    }
}

/// Splits an effect into its programs, or None when `parton-shader` of this version did not make it.
fn programs(effect: &[u8]) -> Option<[&[u8]; 3]> {
    let mut rest = effect.strip_prefix(MAGIC)?;
    let mut next = || {
        let (length, bytes) = rest.split_first_chunk()?;
        let (program, after) = bytes.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        rest = after;
        Some(program)
    };
    let programs = [next()?, next()?, next()?];
    rest.is_empty().then_some(programs)
}

/// The distance between two points of the soft layer in pixels: about two units. It divides the side of
/// a tile, so every point lies in the tile that knows its shapes.
fn coarse(scale: f32) -> u32 {
    match scale {
        scale if scale < 1.0 => 1,
        scale if scale < 2.0 => 2,
        scale if scale < 4.0 => 4,
        _ => 8,
    }
}

/// All in pixels of the frame.
struct Pass {
    size: [f32; 2],
    /// From the middle of one point to the next.
    step: f32,
    tiles: u32,
    soft_size: [f32; 2],
}

/// What the soft parts of all shapes look like, on a coarse grid.
#[derive(Clone)]
struct Layer {
    view: ID3D11RenderTargetView,
    seen: ID3D11ShaderResourceView,
    points: (u32, u32),
}

impl Layer {
    fn new(device: &ID3D11Device, points: (u32, u32)) -> Result<Self> {
        let description = D3D11_TEXTURE2D_DESC {
            Width: points.0,
            Height: points.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            ..Default::default()
        };
        let (mut texture, mut view, mut seen) = (None, None, None);
        // SAFETY: all references outlive the calls.
        unsafe {
            device.CreateTexture2D(&description, None, Some(&mut texture))?;
            let texture = texture.expect("no error, so there is a texture");
            device.CreateRenderTargetView(&texture, None, Some(&mut view))?;
            device.CreateShaderResourceView(&texture, None, Some(&mut seen))?;
        }
        Ok(Self {
            view: view.expect("no error, so there is a view"),
            seen: seen.expect("no error, so there is a view"),
            points,
        })
    }
}

/// Rows of four numbers for a shader.
struct Constants {
    /// None without rows. A shader that reads them anyway gets zeros.
    buffer: Option<ID3D11Buffer>,
    rows: usize,
}

impl Constants {
    fn new(device: &ID3D11Device, rows: usize) -> Result<Self> {
        let mut buffer = None;
        if rows > 0 {
            let bytes = rows * size_of::<[f32; 4]>();
            let description = D3D11_BUFFER_DESC {
                ByteWidth: u32::try_from(bytes).map_err(|_| E_INVALIDARG)?,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            // SAFETY: both references outlive the call.
            unsafe { device.CreateBuffer(&description, None, Some(&mut buffer))? };
        }
        Ok(Self { buffer, rows })
    }

    fn write(&self, context: &ID3D11DeviceContext, rows: &[[f32; 4]]) {
        assert_eq!(rows.len(), self.rows);
        if let Some(buffer) = &self.buffer {
            // SAFETY: `rows` is as big as the buffer, and Direct3D copies it during the call.
            unsafe { context.UpdateSubresource(buffer, 0, None, rows.as_ptr().cast(), 0, 0) };
        }
    }
}

/// The list of tiles for the vertex shader.
struct Tiles {
    buffer: ID3D11Buffer,
    seen: ID3D11ShaderResourceView,
    room: usize,
}

impl Tiles {
    fn new(device: &ID3D11Device, room: usize) -> Result<Self> {
        let description = D3D11_BUFFER_DESC {
            ByteWidth: u32::try_from(room * size_of::<Tile>()).map_err(|_| E_INVALIDARG)?,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
            StructureByteStride: size_of::<Tile>() as u32,
        };
        let (mut buffer, mut seen) = (None, None);
        // SAFETY: all references outlive the calls.
        unsafe {
            device.CreateBuffer(&description, None, Some(&mut buffer))?;
            let buffer = buffer.expect("no error, so there is a buffer");
            device.CreateShaderResourceView(&buffer, None, Some(&mut seen))?;
            Ok(Self {
                buffer,
                seen: seen.expect("no error, so there is a view"),
                room,
            })
        }
    }

    fn write(&self, context: &ID3D11DeviceContext, tiles: &[Tile]) -> Result<()> {
        assert!(tiles.len() <= self.room);
        let mut place = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: Direct3D gives a place as big as the buffer, which has room for all the tiles, until
        // `Unmap`.
        unsafe {
            context.Map(
                &self.buffer,
                0,
                D3D11_MAP_WRITE_DISCARD,
                0,
                Some(&mut place),
            )?;
            tiles
                .as_ptr()
                .copy_to_nonoverlapping(place.pData.cast(), tiles.len());
            context.Unmap(&self.buffer, 0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_effect_is_taken_apart() {
        let parts = |bytes: &[u8]| programs(bytes).map(|parts| parts.map(<[u8]>::to_vec));
        let effect = b"PARTON\x00\x01\x02\x00\x00\x00ab\x00\x00\x00\x00\x01\x00\x00\x00c";
        assert_eq!(
            parts(effect),
            Some([b"ab".to_vec(), b"".to_vec(), b"c".to_vec()])
        );
        for length in 0..effect.len() {
            assert_eq!(parts(&effect[..length]), None, "{length}");
        }
        assert_eq!(parts(&[effect.as_slice(), b"d"].concat()), None);
        assert_eq!(
            parts(&effect.map(|byte| if byte == 1 { 2 } else { byte })),
            None
        );
        assert_eq!(parts(b"PARTON\x00\x01\xff\xff\xff\xffab"), None);
    }
}

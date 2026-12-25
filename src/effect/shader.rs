use std::cell::RefCell;

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC,
    D3D11_CPU_ACCESS_WRITE, D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC,
    D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11VertexShader,
};
use windows_core::Result;

use super::Scene;
use super::tiles::{Tile, tiles};

/// The effect of an app on one device.
pub(super) struct Shader {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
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
        let [vertex, pixel] = programs(effect).ok_or(E_INVALIDARG)?;
        let (mut vertex_shader, mut pixel_shader) = (None, None);
        // SAFETY: the programs come with their length. Direct3D checks them, and refuses what the
        // shader compiler did not make.
        unsafe {
            device.CreateVertexShader(vertex, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(pixel, None, Some(&mut pixel_shader))?;
        }
        Ok(Self {
            device: device.clone(),
            context: context.clone(),
            vertex: vertex_shader.expect("no error, so there is a shader"),
            pixel: pixel_shader.expect("no error, so there is a shader"),
            frame: Constants::new(device, 1)?,
            params: RefCell::new(Constants::new(device, 0)?),
            tiles: RefCell::new(None),
        })
    }

    /// Draws the tiles that the shapes reach. The rest of `view` becomes transparent.
    pub(super) fn run(&self, view: &ID3D11RenderTargetView, scene: Scene) -> Result<()> {
        let (device, context, params) = (&self.device, &self.context, scene.params);
        // SAFETY: the colour outlives the call.
        unsafe { context.ClearRenderTargetView(view, &[0.0; 4]) };
        let tiles = tiles(scene.size, scene.dpi / 96.0, scene.shapes);
        if tiles.is_empty() {
            return Ok(());
        }
        let seen = self.write_tiles(&tiles)?;

        let (width, height) = (scene.size.0 as f32, scene.size.1 as f32);
        let pixel = 96.0 / scene.dpi;
        self.frame
            .write(context, &[[width * pixel, height * pixel, pixel, 0.0]]);
        if self.params.borrow().rows != params.len() {
            self.params.replace(Constants::new(device, params.len())?);
        }
        let params_buffer = self.params.borrow();
        params_buffer.write(context, params);

        let port = D3D11_VIEWPORT {
            Width: width,
            Height: height,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // Set again for every frame: Direct2D and showing the last frame change some of it.
        // SAFETY: Direct3D keeps what it uses alive, and copies the rest.
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(view.clone())]), None);
            context.RSSetViewports(Some(&[port]));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            let buffers = [self.frame.buffer.clone(), params_buffer.buffer.clone()];
            context.VSSetConstantBuffers(0, Some(&buffers[..1]));
            context.VSSetShaderResources(0, Some(&[Some(seen)]));
            context.PSSetConstantBuffers(0, Some(&buffers));
            context.DrawInstanced(4, tiles.len() as u32, 0, 0);
        }
        Ok(())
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
fn programs(effect: &[u8]) -> Option<[&[u8]; 2]> {
    let mut rest = effect.strip_prefix(MAGIC)?;
    let mut next = || {
        let (length, bytes) = rest.split_first_chunk()?;
        let (program, after) = bytes.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        rest = after;
        Some(program)
    };
    let programs = [next()?, next()?];
    rest.is_empty().then_some(programs)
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
        let effect = b"PARTON\x00\x01\x02\x00\x00\x00ab\x01\x00\x00\x00c";
        assert_eq!(parts(effect), Some([b"ab".to_vec(), b"c".to_vec()]));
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

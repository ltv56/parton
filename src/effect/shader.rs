use std::cell::RefCell;

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
    ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11VertexShader,
};
use windows_core::Result;

/// The effect of an app on one device.
pub(super) struct Shader {
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    /// `PartonFrame` in `shader/src/before.hlsl`
    frame: Constants,
    params: RefCell<Constants>,
}

/// The start of what `parton-shader` makes. The last byte goes up when the two have to change together.
const MAGIC: &[u8] = b"PARTON\x00\x01";

impl Shader {
    pub(super) fn new(device: &ID3D11Device, effect: &[u8]) -> Result<Self> {
        let [vertex, pixel] = programs(effect).ok_or(E_INVALIDARG)?;
        let (mut vertex_shader, mut pixel_shader) = (None, None);
        // SAFETY: the programs come with their length. Direct3D checks them, and refuses what the
        // shader compiler did not make.
        unsafe {
            device.CreateVertexShader(vertex, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(pixel, None, Some(&mut pixel_shader))?;
        }
        Ok(Self {
            vertex: vertex_shader.expect("no error, so there is a shader"),
            pixel: pixel_shader.expect("no error, so there is a shader"),
            frame: Constants::new(device, 1)?,
            params: RefCell::new(Constants::new(device, 0)?),
        })
    }

    /// Fills all of `view`.
    pub(super) fn run(
        &self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        view: &ID3D11RenderTargetView,
        size: (u32, u32),
        dpi: f32,
        params: &[[f32; 4]],
    ) -> Result<()> {
        let (width, height) = (size.0 as f32, size.1 as f32);
        let pixel = 96.0 / dpi;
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
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            let buffers = [self.frame.buffer.clone(), params_buffer.buffer.clone()];
            context.PSSetConstantBuffers(0, Some(&buffers));
            context.Draw(3, 0);
        }
        Ok(())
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

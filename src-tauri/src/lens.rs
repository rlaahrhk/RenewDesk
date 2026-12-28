//! 리퀴드 글라스의 굴절. 바 뒤 화면을 그래픽 카드 안에서 복사해 두고 lens.hlsl로 휘어 그린다. 그림은 어디에도 저장하거나 보내지 않는다.
//! 바 자신이 찍히면 거울처럼 끝없이 비치므로 바 창을 화면 캡처에서 뺀다. 갈무리할 때는 `hold`로 잠깐 멈추고 바를 보이게 한다.
use crate::glass::Shape;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::{s, Interface, Result, PCSTR};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::*;

/// 뒤 화면만 움직일 때 다시 그리는 간격. 알약이 움직일 때는 기다리지 않는다.
const FRAME: Duration = Duration::from_millis(33);
const HOLD: Duration = Duration::from_secs(5);

/// 유리 모양에 쓰는 값. tint는 0(맑음)~1(뿌염).
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Look {
    pub light: bool,
    pub tint: f32,
}

#[derive(Default)]
struct State {
    shapes: Vec<Shape>,
    look: Look,
    scale: f32,
    /// 굴절을 켜 두었는지
    on: bool,
    stop: bool,
    /// 이때까지는 화면을 새로 읽지 않고, 바가 갈무리에 나오게 둔다.
    held: Option<Instant>,
    changed: bool,
}
type Shared = Arc<(Mutex<State>, Condvar)>;
static ALL: Mutex<Option<HashMap<isize, Shared>>> = Mutex::new(None);

/// 다른 스레드로 넘기는 그림판. 만든 뒤에는 합성기에 한 번 붙이기만 한다.
pub struct Canvas(pub IDXGISwapChain1);
unsafe impl Send for Canvas {}

fn shared(hwnd: isize) -> Option<Shared> {
    ALL.lock().unwrap().as_ref()?.get(&hwnd).cloned()
}
fn change(hwnd: isize, f: impl FnOnce(&mut State)) {
    if let Some(s) = shared(hwnd) {
        let mut state = s.0.lock().unwrap();
        f(&mut state);
        state.changed = true;
        s.1.notify_all();
    }
}

/// 유리 자리를 알린다. `on`이 꺼지면 화면 읽기를 멈춘다.
pub fn show(hwnd: isize, shapes: &[Shape], look: Look, scale: f32, on: bool) {
    change(hwnd, |s| (s.shapes, s.look, s.scale, s.on) = (shapes.to_vec(), look, scale, on));
}
pub fn stop(hwnd: isize) {
    change(hwnd, |s| s.stop = true);
    ALL.lock().unwrap().get_or_insert_default().remove(&hwnd);
}
/// 화면 갈무리에 바도 나오도록 잠깐 멈춘 그림으로 바꾼다.
pub fn hold() {
    let all: Vec<isize> = ALL.lock().unwrap().iter().flat_map(|m| m.keys().copied()).collect();
    for hwnd in all {
        change(hwnd, |s| s.held = Some(Instant::now() + HOLD));
    }
}

/// `attach`는 그림판을 창에 붙이고, `ready`는 굴절을 보일 수 있게 되거나 못 하게 되면 불린다.
pub fn start(hwnd: isize, attach: impl Fn(Canvas) + Send + 'static, ready: impl Fn(bool) + Send + 'static) {
    let state = Shared::default();
    ALL.lock().unwrap().get_or_insert_default().insert(hwnd, state.clone());
    std::thread::spawn(move || {
        // 그래픽 드라이버가 다시 시작되면 처음부터 만든다. 계속 안 되면 흐린 유리로 남는다.
        for _ in 0..5 {
            {
                let mut s = state.0.lock().unwrap();
                while !s.on && !s.stop {
                    s = state.1.wait(s).unwrap();
                }
                if s.stop {
                    return;
                }
            }
            let result = Lens::new(HWND(hwnd as *mut _)).and_then(|mut lens| {
                attach(Canvas(lens.chain.clone()));
                lens.run(&state, &ready)
            });
            ready(false);
            exclude(hwnd, false);
            match result {
                Ok(()) => return,
                Err(e) => eprintln!("유리 굴절을 멈췄습니다: {e}"),
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

fn exclude(hwnd: isize, on: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(HWND(hwnd as *mut _), if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }.is_ok()
}

/// 셰이더의 cbuffer와 모양이 같아야 한다.
#[repr(C)]
struct Values {
    rect: [f32; 4],
    desk: [f32; 4],
    tint: [f32; 4],
    p0: [f32; 4],
    p1: [f32; 4],
}

impl Values {
    fn new(s: &Shape, look: Look, k: f32, size: (u32, u32)) -> Self {
        let (small, t) = (s.w.min(s.h) / k, look.tint.clamp(0., 1.));
        // 글이 많은 카드는 더 흐리고 진하게 해 읽히게 한다.
        let mix = |pill: f32, card: f32| pill + (card - pill) * s.card;
        let (blur, bend) = (mix(2.5 + t * 16., 16.), mix(1., 0.7));
        let cover = (mix(0.1, 0.46) + t * mix(0.62, 0.4) + if look.light { 0.42 } else { 0. }).min(0.97);
        let [r, g, b] = if look.light { [0.97, 0.97, 0.98] } else { [0.09, 0.095, 0.11] };
        Self {
            rect: [s.x, s.y, s.w, s.h],
            desk: [size.0 as f32, size.1 as f32, s.r, s.o],
            tint: [r, g, b, cover],
            p0: [blur * k, (small * 0.42).min(26.) * k, (small * 0.55).min(34.) * bend * k, 1.],
            p1: [1.12 + t * 0.25, if look.light { 0. } else { 0.3 + t * 0.15 }, 0.1, if look.light { 0.02 } else { 0. }],
        }
    }
}

struct Lens {
    hwnd: HWND,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    output: IDXGIOutput5,
    /// 모니터의 왼쪽 위
    corner: (i32, i32),
    chain: IDXGISwapChain1,
    size: (u32, u32),
    /// 창 뒤의 화면. 흐리게 뽑아 쓰도록 작은 그림들(밉맵)을 함께 둔다.
    desk: Option<(ID3D11Texture2D, ID3D11ShaderResourceView)>,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    values: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
}

fn compile(entry: PCSTR, profile: PCSTR) -> Result<Vec<u8>> {
    let code = include_bytes!("lens.hlsl");
    let mut out = None;
    unsafe {
        D3DCompile(code.as_ptr() as _, code.len(), None, None, None, entry, profile, 0, 0, &mut out, None)?;
        let blob = out.ok_or(E_FAIL)?;
        Ok(std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec())
    }
}
/// `make(&mut 자리)` 꼴로 만들어 주는 함수의 결과를 꺼낸다.
fn made<T>(make: impl FnOnce(Option<*mut Option<T>>) -> Result<()>) -> Result<T> {
    let mut out = None;
    make(Some(&mut out))?;
    out.ok_or(E_FAIL.into())
}

impl Lens {
    fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            // 화면 복사는 그 모니터를 맡은 그래픽 카드로만 할 수 있다.
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
            let (adapter, output, area) = (0..)
                .map_while(|i| factory.EnumAdapters1(i).ok())
                .flat_map(|a| (0..).map_while(move |i| a.EnumOutputs(i).ok().map(|o| (a.clone(), o))))
                .find_map(|(a, o)| o.GetDesc().ok().filter(|d| d.Monitor == monitor).map(|d| (a, o, d.DesktopCoordinates)))
                .ok_or(E_FAIL)?;
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context) = (device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 8,
                Height: 8,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let chain = factory.CreateSwapChainForComposition(&device, &desc, None)?;
            let (vs, ps) = (compile(s!("vs"), s!("vs_5_0"))?, compile(s!("ps"), s!("ps_5_0"))?);
            let buffer = D3D11_BUFFER_DESC { ByteWidth: size_of::<Values>() as u32, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            let sampler = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_MIRROR,
                AddressV: D3D11_TEXTURE_ADDRESS_MIRROR,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut over = D3D11_BLEND_DESC::default();
            over.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            Ok(Self {
                hwnd,
                output: output.cast()?,
                corner: (area.left, area.top),
                chain,
                size: (0, 0),
                desk: None,
                vs: made(|o| device.CreateVertexShader(&vs, None, o))?,
                ps: made(|o| device.CreatePixelShader(&ps, None, o))?,
                values: made(|o| device.CreateBuffer(&buffer, None, o))?,
                sampler: made(|o| device.CreateSamplerState(&sampler, o))?,
                blend: made(|o| device.CreateBlendState(&over, o))?,
                device,
                context,
            })
        }
    }

    /// 창 크기가 바뀌었으면 그림판과 화면 그림을 다시 만든다. 돌려주는 값은 창의 자리.
    fn fit(&mut self) -> Result<RECT> {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r)?;
            let size = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
            if size != self.size {
                self.context.OMSetRenderTargets(None, None);
                self.chain.ResizeBuffers(2, size.0, size.1, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))?;
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: size.0,
                    Height: size.1,
                    MipLevels: 0,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                    ..Default::default()
                };
                let texture = made(|o| self.device.CreateTexture2D(&desc, None, o))?;
                let view = made(|o| self.device.CreateShaderResourceView(&texture, None, o))?;
                (self.desk, self.size) = (Some((texture, view)), size);
            }
        }
        Ok(r)
    }

    fn duplicate(&self) -> Result<IDXGIOutputDuplication> {
        unsafe {
            let copy = self.output.DuplicateOutput1(&self.device, 0, &[DXGI_FORMAT_B8G8R8A8_UNORM])?;
            // 돌려 세운 모니터의 그림은 누워서 온다. 그런 화면에서는 흐린 유리를 쓴다.
            let turned = copy.GetDesc().Rotation;
            if turned == DXGI_MODE_ROTATION_IDENTITY || turned == DXGI_MODE_ROTATION_UNSPECIFIED { Ok(copy) } else { Err(E_FAIL.into()) }
        }
    }

    /// 바뀐 자리 가운데 유리에 비치는 곳이 있는지. 알 수 없으면 있다고 본다.
    fn matters(copy: &IDXGIOutputDuplication, info: &DXGI_OUTDUPL_FRAME_INFO, seen: &[RECT]) -> bool {
        let mut dirty = [RECT::default(); 128];
        let mut need = 0;
        let known = info.TotalMetadataBufferSize > 0 && unsafe { copy.GetFrameDirtyRects(size_of_val(&dirty) as u32, dirty.as_mut_ptr(), &mut need) }.is_ok();
        let mut moves = [DXGI_OUTDUPL_MOVE_RECT::default(); 1];
        let mut moved = 0;
        !known
            || !matches!(unsafe { copy.GetFrameMoveRects(size_of_val(&moves) as u32, moves.as_mut_ptr(), &mut moved) }, Ok(()) if moved == 0)
            || dirty[..need as usize / size_of::<RECT>()].iter().any(|d| seen.iter().any(|s| d.left < s.right && d.right > s.left && d.top < s.bottom && d.bottom > s.top))
    }

    fn run(&mut self, state: &Shared, ready: &impl Fn(bool)) -> Result<()> {
        let hwnd = self.hwnd.0 as isize;
        let (mut copy, mut told, mut hidden, mut failed) = (None::<IDXGIOutputDuplication>, false, false, 0);
        let (mut shapes, mut look, mut scale) = (Vec::new(), Look::default(), 1f32);
        let (mut quiet, mut drawn, mut stale) = (Instant::now(), Instant::now(), true);
        loop {
            // 새 자리가 오면 바로 깨고, 아니면 화면이 오래 멈춰 있을수록 드물게 본다.
            let still = quiet.elapsed();
            let nap = if copy.is_none() { 1 } else if still < Duration::from_millis(400) { 6 } else if still < Duration::from_millis(1500) { 14 } else { 28 };
            let mut redraw = false;
            let (on, held) = {
                let mut s = state.0.lock().unwrap();
                if !s.changed {
                    s = state.1.wait_timeout(s, Duration::from_millis(nap)).unwrap().0;
                }
                if s.stop {
                    return Ok(());
                }
                if std::mem::take(&mut s.changed) {
                    (shapes, look, scale, redraw) = (s.shapes.clone(), s.look, s.scale.max(0.5), true);
                }
                if s.held.is_some_and(|t| t <= Instant::now()) {
                    s.held = None;
                }
                (s.on, s.held.is_some())
            };
            // 전체 화면 게임 등으로 바가 숨어 있거나 꺼 두었으면 화면을 읽지 않는다.
            if !on || !unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
                copy = None;
                if hidden && !on {
                    exclude(hwnd, false);
                    hidden = false;
                }
                if told && !on {
                    ready(false);
                    told = false;
                }
                let s = state.0.lock().unwrap();
                if !s.changed {
                    drop(state.1.wait_timeout(s, Duration::from_millis(300)).unwrap());
                }
                continue;
            }
            if hidden == held {
                copy = None;
                if !exclude(hwnd, !held) {
                    return Err(windows::core::Error::from_win32());
                }
                hidden = !held;
                if hidden {
                    // 바가 빠진 화면이 그려질 때까지 기다린다.
                    std::thread::sleep(Duration::from_millis(80));
                }
            }
            let place = self.fit()?;
            if !held {
                let first = copy.is_none();
                if first {
                    match self.duplicate() {
                        Ok(c) => (copy, failed) = (Some(c), 0),
                        // 잠금 화면이나 관리자 확인 창에서는 잠깐 읽을 수 없다. 그동안 마지막 그림을 둔다.
                        Err(e) if failed > 20 && !told => return Err(e),
                        Err(_) => {
                            failed += 1;
                            std::thread::sleep(Duration::from_millis(500));
                        }
                    }
                }
                if let Some(c) = &copy {
                    let (mut info, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                    match unsafe { c.AcquireNextFrame(if first { 200 } else { 0 }, &mut info, &mut frame) } {
                        Ok(()) => {
                            if let Some(frame) = frame.filter(|_| first || info.LastPresentTime != 0) {
                                let (x, y) = (place.left - self.corner.0, place.top - self.corner.1);
                                let near = 40. * scale;
                                let seen: Vec<RECT> = shapes.iter().map(|s: &Shape| RECT { left: (s.x - near) as i32 + x, top: (s.y - near) as i32 + y, right: (s.x + s.w + near) as i32 + x, bottom: (s.y + s.h + near) as i32 + y }).collect();
                                redraw |= first || Self::matters(c, &info, &seen);
                                self.take(&frame.cast()?, x, y)?;
                                (stale, quiet) = (true, Instant::now());
                                if !told {
                                    ready(true);
                                    told = true;
                                }
                            }
                            unsafe { c.ReleaseFrame() }.or_else(|_| Ok::<_, windows::core::Error>(copy = None))?;
                        }
                        Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                        // 해상도가 바뀌거나 전체 화면이 드나들면 끊긴다. 다시 연다.
                        Err(_) => copy = None,
                    }
                }
            }
            if redraw {
                if std::mem::take(&mut stale) {
                    if let Some((_, view)) = &self.desk {
                        unsafe { self.context.GenerateMips(view) };
                    }
                }
                self.draw(&shapes, look, scale)?;
                // 뒤 화면이 계속 움직여도 정한 간격보다 자주 그리지 않는다. 자리가 바뀌면 기다리다가도 깬다.
                let left = FRAME.saturating_sub(drawn.elapsed());
                drawn = Instant::now();
                let s = state.0.lock().unwrap();
                if !s.changed && !left.is_zero() {
                    drop(state.1.wait_timeout(s, left).unwrap());
                }
            }
        }
    }

    /// 받은 화면에서 창 뒤의 부분만 옮겨 둔다.
    fn take(&self, from: &ID3D11Texture2D, x: i32, y: i32) -> Result<()> {
        let Some((desk, _)) = &self.desk else { return Ok(()) };
        let mut d = D3D11_TEXTURE2D_DESC::default();
        unsafe { from.GetDesc(&mut d) };
        let (l, t) = (x.max(0), y.max(0));
        let (r, b) = ((x + self.size.0 as i32).min(d.Width as i32), (y + self.size.1 as i32).min(d.Height as i32));
        if r > l && b > t {
            let part = D3D11_BOX { left: l as u32, top: t as u32, front: 0, right: r as u32, bottom: b as u32, back: 1 };
            unsafe { self.context.CopySubresourceRegion(desk, 0, (l - x) as u32, (t - y) as u32, 0, from, 0, Some(&part)) };
        }
        Ok(())
    }

    fn draw(&self, shapes: &[Shape], look: Look, scale: f32) -> Result<()> {
        let c = &self.context;
        unsafe {
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let target: ID3D11RenderTargetView = made(|o| self.device.CreateRenderTargetView(&back, None, o))?;
            c.ClearRenderTargetView(&target, &[0.; 4]);
            c.OMSetRenderTargets(Some(&[Some(target)]), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: self.size.0 as f32, Height: self.size.1 as f32, MaxDepth: 1., ..Default::default() }]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            let values = [Some(self.values.clone())];
            c.VSSetConstantBuffers(0, Some(&values));
            c.PSSetConstantBuffers(0, Some(&values));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[self.desk.as_ref().map(|d| d.1.clone())]));
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            for s in shapes {
                let v = Values::new(s, look, scale, self.size);
                c.UpdateSubresource(&self.values, 0, None, &v as *const _ as _, 0, 0);
                c.Draw(4, 0);
            }
            c.PSSetShaderResources(0, Some(&[None]));
            c.OMSetRenderTargets(None, None);
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shader_compiles_and_matches_the_values() {
        assert!(compile(s!("vs"), s!("vs_5_0")).is_ok_and(|c| !c.is_empty()));
        assert!(compile(s!("ps"), s!("ps_5_0")).is_ok_and(|c| !c.is_empty()));
        assert_eq!(size_of::<Values>() % 16, 0);
    }
}

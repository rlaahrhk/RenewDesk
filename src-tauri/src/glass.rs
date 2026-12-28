//! 알약 뒤의 화면을 흐리게 비추는 층. 바 창 안에서 웹 화면 바로 아래에 놓는다.
use crate::lens;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use windows::core::{implement, Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::{E_BOUNDS, E_NOTIMPL, HWND};
use windows::Win32::Graphics::Direct2D::CLSID_D2D1ColorMatrix;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::*;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};
use windows_registry::CURRENT_USER;

/// 흐리게 비출 자리. 바 창 기준 실제 픽셀.
#[derive(Deserialize, Clone, Copy)]
pub struct Shape {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
    pub o: f32,
    /// 글이 많은 카드
    #[serde(default)]
    pub card: f32,
}

/// 화면이 바라는 유리. `bent`는 웹 화면이 굴절에 맞춰 그리고 있다는 뜻이다.
#[derive(Deserialize, Clone, Copy)]
pub struct Want {
    liquid: bool,
    lens: bool,
    bent: bool,
    light: bool,
    tint: f32,
}

/// 유리 테두리의 두께(바 창 기준 배율 1일 때 픽셀)
const RIM: f32 = 3.;

/// 색 행렬 효과. 합성기는 이 이름표만 읽고 실제 그림은 그래픽 카드가 그린다. Windows는 뒤 화면의 색은 바꾸게 해 주지만 휘거나 옮기는 것은 막는다.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    values: [IPropertyValue; 3],
    source: IGraphicsEffectSource,
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok("Color".into())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1ColorMatrix)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        self.values.get(index as usize).cloned().ok_or(E_BOUNDS.into())
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        Ok(self.source.clone())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// 채도와 밝기를 바꾸는 색 행렬(5x4, 줄마다 입력 색 하나).
fn vivid(saturation: f32, light: f32) -> [f32; 20] {
    let (r, g, b, s) = (0.2126 * (1. - saturation), 0.7152 * (1. - saturation), 0.0722 * (1. - saturation), saturation);
    let m = |v: f32| v * light;
    [m(r + s), m(r), m(r), 0., m(g), m(g + s), m(g), 0., m(b), m(b), m(b + s), 0., 0., 0., 0., 1., 0., 0., 0., 0.]
}

/// 뒤 화면의 색을 살리는 붓을 찍어 내는 틀.
fn lens(compositor: &Compositor, saturation: f32, light: f32) -> Result<CompositionEffectFactory> {
    let effect: IGraphicsEffect = Effect {
        values: [
            PropertyValue::CreateSingleArray(&vivid(saturation, light))?.cast()?,
            PropertyValue::CreateUInt32(1)?.cast()?,
            PropertyValue::CreateBoolean(true)?.cast()?,
        ],
        source: CompositionEffectSourceParameter::Create(&"behind".into())?.cast()?,
    }
    .into();
    compositor.CreateEffectFactory(&effect)
}

/// 메인 스레드에 하나만 만드는 합성기. 창마다 층을 따로 둔다.
struct Maker {
    _queue: DispatcherQueueController,
    compositor: Compositor,
}

struct Glass {
    _target: DesktopWindowTarget,
    compositor: Compositor,
    root: ContainerVisual,
    brush: CompositionBackdropBrush,
    /// 테두리와 안쪽 붓의 틀. 효과를 만들지 못하면 흐린 층만 쓴다.
    lenses: Option<(CompositionEffectFactory, CompositionEffectFactory)>,
    panes: Vec<Pane>,
    /// 굴절을 그리는 층(lens.rs). 준비되면 붙는다.
    canvas: Option<SpriteVisual>,
}

struct Layer {
    visual: SpriteVisual,
    outline: CompositionRoundedRectangleGeometry,
    lens: Option<CompositionEffectBrush>,
}
/// 알약 하나: 테두리 층 위에 조금 작은 안쪽 층을 얹는다. 기존 블러에서는 테두리 층만 쓴다.
struct Pane {
    rim: Layer,
    body: Layer,
}

// 합성 객체는 만든 스레드(메인)에서만 다룬다.
thread_local! {
    static MAKER: RefCell<Option<Maker>> = const { RefCell::new(None) };
    static GLASS: RefCell<HashMap<isize, Glass>> = RefCell::new(HashMap::new());
}
/// 굴절을 그릴 준비가 된 창
static BENT: Mutex<Option<HashSet<isize>>> = Mutex::new(None);
static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 블러를 쓸 수 있고 Windows의 '투명 효과'도 켜져 있는지.
pub fn enabled() -> bool {
    READY.load(std::sync::atomic::Ordering::SeqCst)
        && CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_u32("EnableTransparency"))
            .unwrap_or(1)
            != 0
}

impl Maker {
    fn new() -> Result<Self> {
        unsafe {
            let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?;
            Ok(Self { _queue: queue, compositor: Compositor::new()? })
        }
    }
}

fn compositor() -> Result<Compositor> {
    MAKER.with_borrow_mut(|maker| {
        if maker.is_none() {
            *maker = Some(Maker::new()?);
        }
        Ok(maker.as_ref().unwrap().compositor.clone())
    })
}

impl Glass {
    fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let compositor = compositor()?;
            let on = 1i32;
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const i32 as _, 4)?;
            let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
            let root = compositor.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1., Y: 1. })?;
            target.SetRoot(&root)?;
            let brush = compositor.CreateHostBackdropBrush()?;
            let lenses = lens(&compositor, 1.9, 1.45).and_then(|rim| Ok((rim, lens(&compositor, 1.55, 1.06)?))).inspect_err(|e| eprintln!("유리 효과를 쓸 수 없습니다: {e}")).ok();
            Ok(Self { _target: target, compositor, root, brush, lenses, panes: Vec::new(), canvas: None })
        }
    }

    fn layer(&self, factory: Option<&CompositionEffectFactory>) -> Result<Layer> {
        let (visual, outline) = (self.compositor.CreateSpriteVisual()?, self.compositor.CreateRoundedRectangleGeometry()?);
        visual.SetClip(&self.compositor.CreateGeometricClipWithGeometry(&outline)?)?;
        self.root.Children()?.InsertAtTop(&visual)?;
        let lens = factory.map(|f| f.CreateBrush().and_then(|b| b.SetSourceParameter(&"behind".into(), &self.brush).map(|_| b))).transpose()?;
        Ok(Layer { visual, outline, lens })
    }

    /// `liquid`면 테두리가 밝고 색이 살아나는 유리로, 아니면 흐리게만 비춘다.
    fn show(&mut self, shapes: &[Shape], liquid: bool, bent: bool, scale: f32) -> Result<()> {
        if let Some(canvas) = &self.canvas {
            canvas.SetIsVisible(bent)?;
        }
        let shapes = if bent && self.canvas.is_some() { &[] } else { shapes };
        while self.panes.len() < shapes.len() {
            let (rim, body) = (self.lenses.as_ref().map(|l| &l.0), self.lenses.as_ref().map(|l| &l.1));
            let pane = Pane { rim: self.layer(rim)?, body: self.layer(body)? };
            self.panes.push(pane);
        }
        let liquid = liquid && self.lenses.is_some();
        for (i, pane) in self.panes.iter().enumerate() {
            pane.rim.visual.SetIsVisible(i < shapes.len())?;
            pane.body.visual.SetIsVisible(i < shapes.len() && liquid)?;
            let Some(s) = shapes.get(i) else { continue };
            pane.rim.place(s, 0., liquid, &self.brush)?;
            if liquid {
                pane.body.place(s, RIM * scale, true, &self.brush)?;
            }
        }
        Ok(())
    }
}

impl Glass {
    /// 굴절 그림판을 창 전체에 붙인다. 그래픽 드라이버가 다시 시작되면 새것으로 바꾼다.
    fn attach(&mut self, canvas: lens::Canvas) -> Result<()> {
        let surface = unsafe { self.compositor.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&canvas.0)? };
        let brush = self.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.)?;
        brush.SetVerticalAlignmentRatio(0.)?;
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetRelativeSizeAdjustment(Vector2 { X: 1., Y: 1. })?;
        visual.SetBrush(&brush)?;
        visual.SetIsVisible(false)?;
        let all = self.root.Children()?;
        if let Some(old) = self.canvas.take() {
            all.Remove(&old)?;
        }
        all.InsertAtBottom(&visual)?;
        self.canvas = Some(visual);
        Ok(())
    }
}

impl Layer {
    /// 자리에서 `inset`만큼 안쪽에 놓는다. `vivid`가 아니면 흐리게만 비춘다.
    fn place(&self, s: &Shape, inset: f32, vivid: bool, plain: &CompositionBackdropBrush) -> Result<()> {
        let size = Vector2 { X: (s.w - inset * 2.).max(0.), Y: (s.h - inset * 2.).max(0.) };
        let r = (s.r - inset).max(0.);
        match &self.lens {
            Some(lens) if vivid => self.visual.SetBrush(lens)?,
            _ => self.visual.SetBrush(plain)?,
        }
        self.visual.SetOffset(Vector3 { X: s.x + inset, Y: s.y + inset, Z: 0. })?;
        self.visual.SetOpacity(s.o)?;
        self.visual.SetSize(size)?;
        self.outline.SetSize(size)?;
        self.outline.SetCornerRadius(Vector2 { X: r, Y: r })
    }
}

/// 메인 스레드에서 창마다 한 번 부른다. 실패하면 바는 불투명한 배경을 그대로 쓴다.
pub fn start(app: &AppHandle, label: &str, hwnd: HWND) {
    match Glass::new(hwnd) {
        Ok(glass) => {
            GLASS.with_borrow_mut(|all| all.insert(hwnd.0 as isize, glass));
            READY.store(true, std::sync::atomic::Ordering::SeqCst);
            let (id, app, tell, label) = (hwnd.0 as isize, app.clone(), app.clone(), label.to_string());
            let attach = move |canvas| {
                let _ = app.run_on_main_thread(move || {
                    GLASS.with_borrow_mut(|all| {
                        if let Some(Err(e)) = all.get_mut(&id).map(|g| g.attach(canvas)) {
                            eprintln!("유리 굴절을 붙이지 못했습니다: {e}");
                        }
                    })
                });
            };
            let ready = move |on| {
                let mut bent = BENT.lock().unwrap();
                if on { bent.get_or_insert_default().insert(id) } else { bent.get_or_insert_default().remove(&id) };
                let _ = tell.emit_to(label.as_str(), "lens", on);
            };
            lens::start(id, attach, ready);
        }
        Err(e) => eprintln!("배경 블러를 쓸 수 없습니다: {e}"),
    }
}

/// 이 창에서 굴절을 보일 수 있는지. 자리를 그리는 스레드에 먼저 알린다.
pub fn tell(hwnd: isize, shapes: &[Shape], want: Want, scale: f32) -> bool {
    lens::show(hwnd, shapes, lens::Look { light: want.light, tint: want.tint }, scale, want.liquid && want.lens);
    BENT.lock().unwrap().as_ref().is_some_and(|b| b.contains(&hwnd))
}

/// 메인 스레드에서 부른다.
pub fn show(hwnd: isize, shapes: &[Shape], want: Want, scale: f32) {
    GLASS.with_borrow_mut(|all| {
        if let Some(Err(e)) = all.get_mut(&hwnd).map(|g| g.show(shapes, want.liquid, want.bent, scale)) {
            eprintln!("배경 블러를 옮기지 못했습니다: {e}");
        }
    });
}

/// 창을 없애기 전에 메인 스레드에서 부른다.
pub fn stop(hwnd: isize) {
    lens::stop(hwnd);
    if let Some(bent) = BENT.lock().unwrap().as_mut() {
        bent.remove(&hwnd);
    }
    GLASS.with_borrow_mut(|all| all.remove(&hwnd));
}

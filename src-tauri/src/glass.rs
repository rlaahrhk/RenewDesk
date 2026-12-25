//! 알약 뒤의 화면을 흐리게 비추는 층. 바 창 안에서 웹 화면 바로 아래에 놓는다.
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};
use windows_registry::CURRENT_USER;

/// 흐리게 비출 자리. 바 창 기준 실제 픽셀.
#[derive(Deserialize, Clone, Copy)]
pub struct Shape {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    o: f32,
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
    panes: Vec<(SpriteVisual, CompositionRoundedRectangleGeometry)>,
}

// 합성 객체는 만든 스레드(메인)에서만 다룬다.
thread_local! {
    static MAKER: RefCell<Option<Maker>> = const { RefCell::new(None) };
    static GLASS: RefCell<HashMap<isize, Glass>> = RefCell::new(HashMap::new());
}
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
            target.SetRoot(&root)?;
            let brush = compositor.CreateHostBackdropBrush()?;
            Ok(Self { _target: target, compositor, root, brush, panes: Vec::new() })
        }
    }

    fn show(&mut self, shapes: &[Shape]) -> Result<()> {
        while self.panes.len() < shapes.len() {
            let (pane, outline) = (self.compositor.CreateSpriteVisual()?, self.compositor.CreateRoundedRectangleGeometry()?);
            pane.SetBrush(&self.brush)?;
            pane.SetClip(&self.compositor.CreateGeometricClipWithGeometry(&outline)?)?;
            self.root.Children()?.InsertAtTop(&pane)?;
            self.panes.push((pane, outline));
        }
        for (i, (pane, outline)) in self.panes.iter().enumerate() {
            pane.SetIsVisible(i < shapes.len())?;
            let Some(s) = shapes.get(i) else { continue };
            let size = Vector2 { X: s.w, Y: s.h };
            pane.SetOffset(Vector3 { X: s.x, Y: s.y, Z: 0. })?;
            pane.SetOpacity(s.o)?;
            pane.SetSize(size)?;
            outline.SetSize(size)?;
            outline.SetCornerRadius(Vector2 { X: s.r, Y: s.r })?;
        }
        Ok(())
    }
}

/// 메인 스레드에서 창마다 한 번 부른다. 실패하면 바는 불투명한 배경을 그대로 쓴다.
pub fn start(hwnd: HWND) {
    match Glass::new(hwnd) {
        Ok(glass) => {
            GLASS.with_borrow_mut(|all| all.insert(hwnd.0 as isize, glass));
            READY.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Err(e) => eprintln!("배경 블러를 쓸 수 없습니다: {e}"),
    }
}

/// 메인 스레드에서 부른다.
pub fn show(hwnd: isize, shapes: &[Shape]) {
    GLASS.with_borrow_mut(|all| {
        if let Some(Err(e)) = all.get_mut(&hwnd).map(|g| g.show(shapes)) {
            eprintln!("배경 블러를 옮기지 못했습니다: {e}");
        }
    });
}

/// 창을 없애기 전에 메인 스레드에서 부른다.
pub fn stop(hwnd: isize) {
    GLASS.with_borrow_mut(|all| all.remove(&hwnd));
}

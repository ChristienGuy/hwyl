use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

slint::include_modules!();

const HOLD_MS: u64 = 120 + 700;
const FADE_OUT_MS: u64 = 200;

struct Args {
    accessory: bool,
    hud_test: Option<u64>,
    theme: i32,
    tray: bool,
    snapshot: Option<String>,
    hud_kind: String,
}

fn parse_args() -> Args {
    let mut a = Args {
        accessory: false,
        hud_test: None,
        theme: 0,
        tray: true,
        snapshot: None,
        hud_kind: "left-third".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--accessory" => a.accessory = true,
            "--no-tray" => a.tray = false,
            "--hud-test" => a.hud_test = Some(3),
            "--delay" => a.hud_test = it.next().and_then(|s| s.parse().ok()),
            "--snapshot" => a.snapshot = it.next(),
            "--hud" => a.hud_kind = it.next().unwrap_or_default(),
            "--light" => a.theme = 1,
            "--dark" => a.theme = 2,
            _ => eprintln!("unknown arg {arg}"),
        }
    }
    a
}

fn region(id: &str) -> (&'static str, f32, f32, bool) {
    match id {
        "left-half" => ("LEFT ½", 0.0, 0.5, false),
        "left-third" => ("LEFT ⅓", 0.0, 1.0 / 3.0, false),
        "left-two-thirds" => ("LEFT ⅔", 0.0, 2.0 / 3.0, false),
        "right-half" => ("RIGHT ½", 0.5, 0.5, false),
        "maximise" => ("MAXIMISE", 0.0, 1.0, false),
        "next-display" => ("NEXT DISPLAY", 0.0, 1.0, true),
        _ => ("LEFT ⅓", 0.0, 1.0 / 3.0, false),
    }
}

fn now() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    format!("{}.{:03}", t.as_secs(), t.subsec_millis())
}

fn fire_hud(settings: &SettingsWindow, hud: &Hud, generation: &Rc<Cell<u64>>, id: &str) {
    let (label, x, w, display) = region(id);
    hud.set_label(SharedString::from(label));
    hud.set_region_x(x);
    hud.set_region_w(w);
    hud.set_display_move(display);
    hud.set_dark(settings.global::<Theme>().get_dark());

    // Bottom-middle of the primary display, via the winit window of the settings window.
    let scale = hud.window().scale_factor();
    if let Some(Some(mon)) = settings.window().with_winit_window(|w| w.primary_monitor()) {
        let (mp, ms) = (mon.position(), mon.size());
        let (hw, hh) = ((220.0 * scale) as i32, (150.0 * scale) as i32);
        let x = mp.x + (ms.width as i32 - hw) / 2;
        let y = mp.y + ms.height as i32 - hh - (140.0 * scale) as i32;
        hud.window().set_position(slint::PhysicalPosition::new(x, y));
    }

    hud.set_shown(false);
    hud.show().unwrap();
    // Click-through: winit maps this to -[NSWindow setIgnoresMouseEvents:YES].
    hud.window().with_winit_window(|w| {
        let _ = w.set_cursor_hittest(false);
    });
    hud.set_shown(true);
    eprintln!("{} HUD shown: {label}", now());

    let gen_now = generation.get() + 1;
    generation.set(gen_now);
    let (h1, g1) = (hud.as_weak(), generation.clone());
    slint::Timer::single_shot(Duration::from_millis(HOLD_MS), move || {
        if g1.get() != gen_now {
            return;
        }
        let Some(hud) = h1.upgrade() else { return };
        hud.set_shown(false);
        let (h2, g2) = (hud.as_weak(), g1.clone());
        slint::Timer::single_shot(Duration::from_millis(FADE_OUT_MS + 20), move || {
            if g2.get() == gen_now {
                if let Some(h) = h2.upgrade() {
                    let _ = h.hide();
                    eprintln!("{} HUD hidden", now());
                }
            }
        });
    });
}

fn save_png(win: &slint::Window, path: &str) {
    let buf = win.take_snapshot().expect("snapshot");
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut enc = png::Encoder::new(file, buf.width(), buf.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(buf.as_bytes()).unwrap();
    eprintln!("{} saved {path} ({}x{})", now(), buf.width(), buf.height());
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args();

    let mut elb = winit::event_loop::EventLoop::with_user_event();
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        if args.accessory {
            elb.with_activation_policy(ActivationPolicy::Accessory);
        }
    }
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_event_loop_builder(elb)
        .select()?;

    let settings = SettingsWindow::new()?;
    settings.global::<Theme>().set_mode(args.theme);
    if let Ok(m) = std::env::var("HELM_MONO") {
        settings.global::<Theme>().set_mono(m.into());
    }
    let shortcuts = vec![
        ("Left half / thirds", "←", 0),
        ("Right half / thirds", "→", 0),
        ("Maximise", "Space", 1),
        ("Centre", "↓", 1),
        ("Restore", "↑", 1),
        ("Previous display", "[", 2),
        ("Next display", "]", 2),
    ]
    .into_iter()
    .map(|(n, k, g)| Shortcut { name: n.into(), key: k.into(), group: g })
    .collect::<Vec<_>>();
    settings.set_shortcuts(ModelRc::new(VecModel::from(shortcuts)));

    let hud = Hud::new()?;
    let generation = Rc::new(Cell::new(0u64));

    {
        let (s, h, g) = (settings.as_weak(), hud.as_weak(), generation.clone());
        settings.on_preview(move |id| {
            fire_hud(&s.unwrap(), &h.unwrap(), &g, &id);
        });
    }
    {
        let (s, h, g) = (settings.as_weak(), hud.as_weak(), generation.clone());
        settings.on_preview_delayed(move || {
            let (s, h, g) = (s.clone(), h.clone(), g.clone());
            slint::Timer::single_shot(Duration::from_secs(3), move || {
                fire_hud(&s.unwrap(), &h.unwrap(), &g, "left-third");
            });
        });
    }
    settings.on_open_settings(|| {
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
            .spawn();
    });

    let _tray = if args.tray {
        let tray = Tray::new()?;
        let s = settings.as_weak();
        tray.on_open_settings(move || {
            let _ = s.unwrap().show();
        });
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
        Some(tray)
    } else {
        None
    };

    if let Some(delay) = args.hud_test {
        let (s, h, g) = (settings.as_weak(), hud.as_weak(), generation.clone());
        eprintln!("{} hud-test armed: firing in {delay}s", now());
        slint::Timer::single_shot(Duration::from_secs(delay), move || {
            fire_hud(&s.unwrap(), &h.unwrap(), &g, "left-third");
        });
    }

    if let Some(dir) = args.snapshot.clone() {
        let (s, h, g) = (settings.as_weak(), hud.as_weak(), generation.clone());
        let name = ["system", "light", "dark"][args.theme as usize];
        let kind = args.hud_kind.clone();
        slint::Timer::single_shot(Duration::from_millis(1500), move || {
            let (st, hd) = (s.unwrap(), h.unwrap());
            save_png(st.window(), &format!("{dir}/settings-{name}.png"));
            fire_hud(&st, &hd, &g, &kind);
            let (h, dir, kind) = (hd.as_weak(), dir.clone(), kind.clone());
            slint::Timer::single_shot(Duration::from_millis(500), move || {
                save_png(h.unwrap().window(), &format!("{dir}/hud-{kind}-{name}.png"));
                slint::Timer::single_shot(Duration::from_millis(800), || {
                    let _ = slint::quit_event_loop();
                });
            });
        });
    }

    eprintln!("{} pid {}", now(), std::process::id());
    settings.show()?;
    slint::run_event_loop_until_quit()?;
    Ok(())
}

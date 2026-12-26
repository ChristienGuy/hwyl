//! Kit storybook: a sidebar of components, one page each.
//!
//! ```sh
//! just storybook                # first page
//! just storybook button         # open at a page
//! just storybook --mode=dark    # light | dark; follows the system by default
//! # Draw a page to a PNG with no window (default 1040x760):
//! cargo run -p storybook --features snapshot -- button --png=out.png --size=1040x1400
//! just stories-check            # every story against its baseline
//! just stories-accept           # keep the new renders
//! ```

mod shell;
#[cfg(feature = "snapshot")]
mod snapshots;

use anyhow::{Context as _, Result, bail};
use gpui_kit::{
    App, AppContext as _, Bounds, Pixels, Size, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use kit::Mode;
use shell::Shell;

struct Args {
    page: usize,
    mode: Option<Mode>,
    size: Size<Pixels>,
    png: Option<String>,
}

impl Args {
    fn parse(args: impl Iterator<Item = String>) -> Result<Self> {
        let mut parsed = Self {
            page: 0,
            mode: None,
            size: size(px(1040.), px(760.)),
            png: None,
        };
        for arg in args {
            match arg.split_once('=') {
                Some(("--mode", "light")) => parsed.mode = Some(Mode::Light),
                Some(("--mode", "dark")) => parsed.mode = Some(Mode::Dark),
                Some(("--png", path)) => parsed.png = Some(path.into()),
                Some(("--size", wh)) => {
                    let (w, h) = wh.split_once('x').context("--size=WIDTHxHEIGHT")?;
                    parsed.size = size(px(w.parse()?), px(h.parse()?));
                }
                None if !arg.starts_with('-') => parsed.page = find_page(&arg)?,
                _ => bail!("unknown argument {arg} (or it needs `--features snapshot`)"),
            }
        }
        Ok(parsed)
    }
}

fn find_page(slug: &str) -> Result<usize> {
    let slugs: Vec<String> = kit::stories::pages().iter().map(|p| p.slug()).collect();
    slugs
        .iter()
        .position(|s| s == slug)
        .with_context(|| format!("no page {slug}; pages: {}", slugs.join(", ")))
}

fn main() -> Result<()> {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "snapshot")]
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--check"] => return snapshots::check(),
        ["--accept"] => return snapshots::accept(),
        ref args if args.contains(&"--check") || args.contains(&"--accept") => {
            bail!("--check and --accept cover every page and take no other arguments")
        }
        _ => {}
    }
    let args = Args::parse(args.into_iter())?;
    if args.png.is_some() {
        return png(args);
    }
    gpui_kit::application().run(move |cx| open(args, cx));
    Ok(())
}

fn open(args: Args, cx: &mut App) {
    kit::init(cx);
    kit::window_keys::init(cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None, args.size, cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Hwyl kit".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let shell = cx.new(|cx| Shell::new(args.page, args.mode, window, cx));
        cx.new(|cx| gpui_kit::base::Root::new(shell, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(err) = opened.await {
            eprintln!("storybook window failed to open: {err:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.activate(true);
}

#[cfg(feature = "snapshot")]
fn png(args: Args) -> Result<()> {
    let path = args.png.context("--png=PATH")?;
    kit::snapshot::Windowless::new()
        .render(args.size, |window, cx| {
            cx.new(|cx| Shell::new(args.page, args.mode, window, cx))
        })?
        .save(&path)?;
    println!("wrote {path}");
    Ok(())
}

#[cfg(not(feature = "snapshot"))]
fn png(_: Args) -> Result<()> {
    bail!("--png needs `--features snapshot`")
}

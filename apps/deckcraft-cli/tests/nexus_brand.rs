//! NexusOffice: the CLI is installed as `nexus-slide-cli` (the app as `nexus-slide`), so what it
//! prints names those, never upstream's product, binaries or community links.

use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_deckcraft-cli")).args(args).output().unwrap()
}

fn all(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn upstream_free(text: &str) {
    // `deck.deckcraft --print` (a file name, then a flag) is fine; the app binary is not.
    for bad in ["DeckCraft", "ArtCraft", "deckcraft-cli", "`deckcraft ", " deckcraft --control", "artcraft", "discord", "storytold"] {
        assert!(!text.contains(bad), "{bad:?} in: {text}");
    }
}

#[test]
fn version_and_usage_name_nexus_slides_cli() {
    let v = all(&cli(&["--version"]));
    assert!(v.starts_with("nexus-slide-cli "), "{v}");
    let usage = all(&cli(&[]));
    assert!(usage.starts_with("nexus-slide-cli works on Nexus Slide presentations"), "{usage}");
    upstream_free(&usage);
}

#[test]
fn every_help_page_and_the_links_are_nexus() {
    let mut pages = vec![all(&cli(&["help"])), all(&cli(&["links"]))];
    for sub in ["info", "render", "render-transition", "convert", "run", "commands", "describe", "app", "mcp", "bench", "links", "version"] {
        pages.push(all(&cli(&["help", sub])));
    }
    for page in pages {
        upstream_free(&page);
    }
    let links = all(&cli(&["links"]));
    assert!(links.contains("https://github.com/sonnytech-vn/deckcraft"), "{links}");
    // Bridge mode now takes the control token first (upstream); a token for no running app still
    // reaches the "no app on this port" answer, which must name Nexus Slide.
    let app = all(&cli(&["app", "--port", "1", "--control-token", &"0".repeat(64), "slide.new"]));
    assert!(app.contains("no Nexus Slide app on port 1") && app.contains("`nexus-slide --control 1`"), "{app}");
}

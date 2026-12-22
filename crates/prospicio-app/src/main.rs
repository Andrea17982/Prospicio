//! Prospicio: trova gli account e le tracce che hai lasciato online e ti aiuta a cancellarli.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod demo;
mod i18n;
mod pages;
mod platform;
mod theme;
mod widgets;

use std::path::PathBuf;
use std::sync::Arc;

use app::{ICON_RGBA, PAGE_KEYS, Prospicio};
use prospicio_core::engine::{self, Config};
use prospicio_core::net::Net;
use prospicio_core::sources::{email, username};
use prospicio_core::vault::SystemVault;
use rust_glass::prelude::*;

fn data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Prospicio"))
}

fn main() -> Result<(), String> {
    if let Some(dir) = std::env::var_os("PROSPICIO_CAPTURE") {
        return demo::capture(&PathBuf::from(dir));
    }
    let wanted = std::env::args().find_map(|a| a.strip_prefix("--tab=").map(String::from));
    let page = wanted.and_then(|k| PAGE_KEYS.iter().position(|p| *p == k)).unwrap_or(0);
    let dir = data_dir().ok_or("cartella dei dati non disponibile")?;
    let net = Net::new()?;
    let options = Options {
        title: "Prospicio".into(),
        icon: Some(rust_glass::WindowIcon { width: 64, height: 64, rgba: ICON_RGBA.to_vec() }),
        size: (1120.0, 760.0),
        min_size: (860.0, 600.0),
        ..Default::default()
    };
    let start = move |waker: Option<rust_glass::Waker>| {
        engine::start(Config {
            dir,
            vault: Arc::new(SystemVault),
            net,
            user_sites: username::load(),
            email_sites: email::load(),
            google: prospicio_core::ownership::google(),
            wake: Arc::new(move || {
                if let Some(w) = &waker {
                    w.wake();
                }
            }),
        })
    };
    run(options, Prospicio::new(page, Some(Box::new(start))))
}

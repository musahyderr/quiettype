//! mello: the code behind Quiet Type. Each block of the app is one module.

pub mod paths;

pub mod hotkey;
pub mod keymap;
pub mod audio;
pub mod stt;
pub mod llama;
pub mod typing;
pub mod pipeline;
pub mod instance;
pub mod db;
pub mod foreground;
pub mod catalog;
pub mod download;
pub mod setup;
pub mod console;
pub mod languages;
pub mod score;
pub mod hardware;
pub mod words;
pub mod meant;
pub mod app;
pub mod control;
pub mod i18n;
pub mod history;
pub mod autostart;
pub mod mic_access;
pub mod system;
pub mod update;

#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(target_os = "linux")]
pub mod linux;

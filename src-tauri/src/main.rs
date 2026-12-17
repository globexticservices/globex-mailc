//! Globex MailC en el ordenador. Todo está en la biblioteca (lib.rs), compartida con Android.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    globex_mailc_lib::run()
}
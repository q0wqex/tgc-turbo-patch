//! Minimal GUI front-end. It does not duplicate patch logic: every button
//! re-launches this very executable with the matching CLI flags and streams
//! its output into the log pane.

use eframe::egui;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

enum Msg {
    Line(String),
    Done(bool),
}

#[derive(Default)]
struct Flags {
    slim: bool,
    close_tgc: bool,
    keep_dpi: bool,
    keep_wmode: bool,
    keep_launcher: bool,
    keep_updater: bool,
    no_http2: bool,
    no_auto_priority: bool,
}

struct App {
    flags: Flags,
    asar: String,
    log: String,
    running: bool,
    silent: bool,
    status: String,
    status_buf: String,
    refresh_status: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl App {
    fn new() -> Self {
        let (tx, rx) = channel();
        let mut app = App {
            flags: Flags {
                slim: true,
                close_tgc: true,
                ..Flags::default()
            },
            asar: String::new(),
            log: String::new(),
            running: false,
            silent: false,
            status: String::new(),
            status_buf: String::new(),
            refresh_status: true,
            tx,
            rx,
        };
        app.log
            .push_str("Готово. Закройте Tortuga Game Club перед патчем/откатом.\n");
        app
    }

    fn patch_args(&self) -> Vec<String> {
        let f = &self.flags;
        let mut a = Vec::new();
        if f.close_tgc {
            a.push("--close-tgc".to_string());
        }
        for (on, flag) in [
            (f.slim, "--slim"),
            (f.keep_dpi, "--keep-dpi"),
            (f.keep_wmode, "--keep-wmode"),
            (f.keep_launcher, "--keep-launcher"),
            (f.keep_updater, "--keep-updater"),
            (f.no_http2, "--no-http2"),
            (f.no_auto_priority, "--no-auto-priority"),
        ] {
            if on {
                a.push(flag.to_string());
            }
        }
        a
    }

    fn run(&mut self, ctx: &egui::Context, title: &str, mut args: Vec<String>) {
        if self.running {
            return;
        }
        if !self.asar.trim().is_empty() {
            args.push("--asar".to_string());
            args.push(self.asar.trim().to_string());
        }
        self.running = true;
        self.silent = title == "__status__";
        if !self.silent {
            self.log.push_str(&format!("\n>>> {title}\n"));
        } else {
            self.status_buf.clear();
        }

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let exe = match std::env::current_exe() {
                Ok(e) => e,
                Err(e) => {
                    let _ = tx.send(Msg::Line(format!("[ERR] {e}")));
                    let _ = tx.send(Msg::Done(false));
                    ctx.request_repaint();
                    return;
                }
            };
            let mut cmd = Command::new(exe);
            cmd.args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .stdin(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            }
            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Msg::Line(format!("[ERR] {e}")));
                    let _ = tx.send(Msg::Done(false));
                    ctx.request_repaint();
                    return;
                }
            };
            let mut readers = Vec::new();
            if let Some(out) = child.stdout.take() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                readers.push(thread::spawn(move || {
                    for line in lossy_lines(out) {
                        let _ = tx.send(Msg::Line(line));
                        ctx.request_repaint();
                    }
                }));
            }
            if let Some(err) = child.stderr.take() {
                let (tx, ctx) = (tx.clone(), ctx.clone());
                readers.push(thread::spawn(move || {
                    for line in lossy_lines(err) {
                        let _ = tx.send(Msg::Line(line));
                        ctx.request_repaint();
                    }
                }));
            }
            for r in readers {
                let _ = r.join();
            }
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            let _ = tx.send(Msg::Done(ok));
            ctx.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Line(l) => {
                    let dst = if self.silent {
                        &mut self.status_buf
                    } else {
                        &mut self.log
                    };
                    dst.push_str(&l);
                    dst.push('\n');
                }
                Msg::Done(ok) => {
                    self.running = false;
                    if self.silent {
                        self.status = self
                            .status_buf
                            .lines()
                            .skip(1)
                            .collect::<Vec<_>>()
                            .join("\n");
                        self.silent = false;
                    } else {
                        self.log.push_str(if ok {
                            "<<< Готово\n"
                        } else {
                            "<<< Завершено с ошибкой\n"
                        });
                        self.refresh_status = true;
                    }
                }
            }
        }
        if self.refresh_status && !self.running {
            self.refresh_status = false;
            self.run(&ctx, "__status__", vec!["--status".into()]);
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(format!("TGC Turbo Patch v{}", env!("CARGO_PKG_VERSION")));
            ui.add_space(6.0);
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(if self.status.is_empty() {
                        "Читаю статус..."
                    } else {
                        &self.status
                    })
                    .monospace(),
                );
            });
            ui.add_space(6.0);

            ui.label("Параметры патча:");
            ui.checkbox(
                &mut self.flags.slim,
                "Slim — вырезать мёртвые dev-пакеты и ES5-бандлы (app.asar ~217 → ~50 МБ)",
            );
            ui.checkbox(
                &mut self.flags.close_tgc,
                "Закрывать Tortuga Game Club автоматически, если запущен (перед патчем и откатом)",
            );
            ui.collapsing(
                "Отключить оптимизации (для диагностики)",
                |ui| {
                    ui.checkbox(
                        &mut self.flags.keep_dpi,
                        "Не фиксировать масштаб (keep-dpi)",
                    );
                    ui.checkbox(
                        &mut self.flags.keep_wmode,
                        "Оставить wmode=transparent (keep-wmode)",
                    );
                    ui.checkbox(
                        &mut self.flags.keep_launcher,
                        "Не скрывать лаунчер в игре (keep-launcher)",
                    );
                    ui.checkbox(
                        &mut self.flags.keep_updater,
                        "Оставить автообновление раз в 6 мин (keep-updater)",
                    );
                    ui.checkbox(
                        &mut self.flags.no_http2,
                        "HTTP/1.1 вместо HTTP/2 (no-http2)",
                    );
                    ui.checkbox(
                        &mut self.flags.no_auto_priority,
                        "Без авто-приоритета процессов (no-auto-priority)",
                    );
                },
            );

            ui.horizontal(|ui| {
                ui.label("app.asar:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.asar)
                        .hint_text("пусто = автоопределение")
                        .desired_width(f32::INFINITY),
                );
            });
            ui.add_space(6.0);

            ui.add_enabled_ui(!self.running, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let big = egui::vec2(150.0, 32.0);
                    if ui
                        .add(egui::Button::new("Пропатчить").min_size(big))
                        .clicked()
                    {
                        let a = self.patch_args();
                        self.run(&ctx, "Патч", a);
                    }
                    if ui
                        .add(egui::Button::new("Откатить").min_size(big))
                        .clicked()
                    {
                        self.run(&ctx, "Откат", {
                            let mut a = vec!["--restore".to_string()];
                            if self.flags.close_tgc {
                                a.push("--close-tgc".to_string());
                            }
                            a
                        });
                    }
                    if ui
                        .add(egui::Button::new("Очистить кэш").min_size(big))
                        .clicked()
                    {
                        self.run(&ctx, "Очистка кэша", vec!["--clear-cache".into()]);
                    }
                    if ui.add(egui::Button::new("Статус").min_size(big)).clicked() {
                        self.refresh_status = true;
                    }
                    if ui
                        .add(egui::Button::new("Ярлык Аватарии").min_size(big))
                        .clicked()
                    {
                        self.run(&ctx, "Ярлык", vec!["--shortcut".into()]);
                    }
                });
            });
            if self.running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Выполняется...");
                });
            }

            ui.add_space(6.0);
            ui.separator();
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(&self.log).monospace())
                            .selectable(true),
                    );
                });
        });
    }
}

pub fn run() -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 560.0])
            .with_min_inner_size([520.0, 400.0]),
        ..Default::default()
    };
    eframe::run_native(
        "TGC Turbo Patch",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
    .map_err(|e| e.to_string())
}

/// Reads a stream line by line, never stopping early on invalid UTF-8
/// (stopping would close the pipe and make the child's println! panic).
fn lossy_lines<R: Read>(r: R) -> impl Iterator<Item = String> {
    let mut rd = BufReader::new(r);
    std::iter::from_fn(move || {
        let mut buf = Vec::new();
        match rd.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(String::from_utf8_lossy(&buf).trim_end().to_string()),
        }
    })
}

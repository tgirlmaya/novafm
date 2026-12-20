use eframe::egui;
use std::{fs, io, path::{Path, PathBuf}, sync::mpsc};

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    is_hidden: bool,
}

struct FileExplorer {
    current_dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
    selected: Option<PathBuf>,
    search: String,
    renaming: Option<PathBuf>,
    rename_text: String,
    pending_g: bool,
    show_hidden: bool,
    places: Vec<Place>,
    tasks: Vec<Task>,
    next_task_id: u64,
    tx: mpsc::Sender<TaskDone>,
    rx: mpsc::Receiver<TaskDone>,
    clipboard: Option<PathBuf>,
    theme: usize,
    history: Vec<PathBuf>,
    history_pos: usize,
}

fn read_entries(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        entries.push(Entry {
            is_hidden: name.starts_with('.'),
            name,
            path: item.path(),
            is_dir: item.path().is_dir(),
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(entries)
}

struct Place {
    icon: &'static str,
    name: &'static str,
    path: PathBuf,
}

struct Task {
    id: u64,
    label: String,
}

struct TaskDone {
    id: u64,
    result: Result<(), String>,
}

fn default_places() -> Vec<Place> {
    let candidates = [
        ("\u{f015}", "Home", dirs::home_dir()),
        ("\u{f108}", "Desktop", dirs::desktop_dir()),
        ("\u{f15c}", "Documents", dirs::document_dir()),
        ("\u{f019}", "Downloads", dirs::download_dir()),
        ("\u{f03e}", "Pictures", dirs::picture_dir()),
        ("\u{f001}", "Music", dirs::audio_dir()),
        ("\u{f03d}", "Videos", dirs::video_dir()),
    ];

    let mut places: Vec<Place> = candidates
        .into_iter()
        .filter_map(|(icon, name, path)| {
            path.filter(|p| p.exists()).map(|path| Place { icon, name, path })
        })
        .collect();

    #[cfg(unix)]
    places.push(Place { icon: "\u{f0a0}", name: "Root", path: PathBuf::from("/") });

    places
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

/// Picks "name", or "name copy 1", "name copy 2"... so we never overwrite.
fn unique_dest(dir: &Path, src: &Path) -> PathBuf {
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "copy".to_string());
    let mut dest = dir.join(&name);
    let mut n = 1;
    while dest.exists() {
        dest = dir.join(format!("{name} copy {n}"));
        n += 1;
    }
    dest
}

fn copy_recursive(src: &Path, dest: &Path) -> io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dest)?;
        for item in fs::read_dir(src)? {
            let item = item?;
            copy_recursive(&item.path(), &dest.join(item.file_name()))?;
        }
    } else {
        fs::copy(src, dest)?;
    }
    Ok(())
}

struct Theme {
    name: &'static str,
    dark: bool,
    bg: egui::Color32,         // main background
    surface: egui::Color32,    // buttons, popups
    surface_hi: egui::Color32, // hover, selected rows, borders
    text_box: egui::Color32,   // search box background
    text: egui::Color32,
    accent: egui::Color32,
    folder: egui::Color32,
    error: egui::Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

const THEMES: &[Theme] = &[
    Theme {
        name: "Catppuccin Mocha", dark: true,
        bg: rgb(30, 30, 46), surface: rgb(40, 40, 58), surface_hi: rgb(69, 71, 90),
        text_box: rgb(24, 24, 37), text: rgb(205, 214, 244), accent: rgb(137, 180, 250),
        folder: rgb(249, 226, 175), error: rgb(243, 139, 168),
    },
    Theme {
        name: "Catppuccin Latte", dark: false,
        bg: rgb(239, 241, 245), surface: rgb(230, 233, 239), surface_hi: rgb(204, 208, 218),
        text_box: rgb(255, 255, 255), text: rgb(76, 79, 105), accent: rgb(30, 102, 245),
        folder: rgb(223, 142, 29), error: rgb(210, 15, 57),
    },
    Theme {
        name: "Nord", dark: true,
        bg: rgb(46, 52, 64), surface: rgb(59, 66, 82), surface_hi: rgb(67, 76, 94),
        text_box: rgb(36, 41, 51), text: rgb(216, 222, 233), accent: rgb(136, 192, 208),
        folder: rgb(235, 203, 139), error: rgb(191, 97, 106),
    },
    Theme {
        name: "Gruvbox", dark: true,
        bg: rgb(40, 40, 40), surface: rgb(60, 56, 54), surface_hi: rgb(80, 73, 69),
        text_box: rgb(29, 32, 33), text: rgb(235, 219, 178), accent: rgb(131, 165, 152),
        folder: rgb(250, 189, 47), error: rgb(251, 73, 52),
    },
    Theme {
        name: "Dracula", dark: true,
        bg: rgb(40, 42, 54), surface: rgb(52, 55, 70), surface_hi: rgb(68, 71, 90),
        text_box: rgb(33, 34, 44), text: rgb(248, 248, 242), accent: rgb(189, 147, 249),
        folder: rgb(241, 250, 140), error: rgb(255, 85, 85),
    },
    Theme {
        name: "Tokyo Night", dark: true,
        bg: rgb(26, 27, 38), surface: rgb(36, 40, 59), surface_hi: rgb(52, 59, 88),
        text_box: rgb(22, 22, 30), text: rgb(192, 202, 245), accent: rgb(122, 162, 247),
        folder: rgb(224, 175, 104), error: rgb(247, 118, 142),
    },
];

fn darken(c: egui::Color32, factor: f32) -> egui::Color32 {
    rgb(
        (c.r() as f32 * factor) as u8,
        (c.g() as f32 * factor) as u8,
        (c.b() as f32 * factor) as u8,
    )
}

impl FileExplorer {
    fn new() -> Self {
        let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let entries = read_entries(&current_dir).unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        let history = vec![current_dir.clone()];
        Self {
            current_dir,
            entries,
            error: None,
            selected: None,
            search: String::new(),
            renaming: None,
            rename_text: String::new(),
            pending_g: false,
            show_hidden: false,
            places: default_places(),
            tasks: Vec::new(),
            next_task_id: 0,
            tx,
            rx,
            clipboard: None,
            theme: 0,
            history,
            history_pos: 0,
        }
    }

    /// Loads a folder. Returns true if it worked. Does NOT touch history.
    fn open_dir(&mut self, path: PathBuf) -> bool {
        match read_entries(&path) {
            Ok(entries) => {
                self.current_dir = path;
                self.entries = entries;
                self.error = None;
                self.selected = None;
                self.search.clear();
                self.renaming = None;
                true
            }
            Err(e) => {
                self.error = Some(format!("Can't open {}: {e}", path.display()));
                false
            }
        }
    }

    /// Normal navigation: loads the folder and records it in history.
    fn navigate(&mut self, path: PathBuf) {
        if self.open_dir(path.clone()) && self.history[self.history_pos] != path {
            self.history.truncate(self.history_pos + 1);
            self.history.push(path);
            self.history_pos += 1;
        }
    }

    fn go_back(&mut self) {
        if self.history_pos > 0 {
            let path = self.history[self.history_pos - 1].clone();
            if self.open_dir(path) {
                self.history_pos -= 1;
            }
        }
    }

    fn go_forward(&mut self) {
        if self.history_pos + 1 < self.history.len() {
            let path = self.history[self.history_pos + 1].clone();
            if self.open_dir(path) {
                self.history_pos += 1;
            }
        }
    }

    /// Re-read the current folder without touching search or selection.
    fn reload(&mut self) {
        if let Ok(entries) = read_entries(&self.current_dir) {
            self.entries = entries;
        }
    }

    fn spawn_task<F>(&mut self, ctx: &egui::Context, label: String, work: F)
    where
        F: FnOnce() -> Result<(), String> + Send + 'static,
    {
        let id = self.next_task_id;
        self.next_task_id += 1;
        self.tasks.push(Task { id, label });

        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = work();
            let _ = tx.send(TaskDone { id, result });
            ctx.request_repaint();
        });
    }
}

impl eframe::App for FileExplorer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let mut any_finished = false;
        while let Ok(done) = self.rx.try_recv() {
            self.tasks.retain(|t| t.id != done.id);
            if let Err(e) = done.result {
                self.error = Some(e);
            }
            any_finished = true;
        }
        if any_finished {
            self.reload();
        }

        let mut target: Option<PathBuf> = None;
        let mut clicked: Option<PathBuf> = None;
        let mut to_open: Option<PathBuf> = None;
        let mut to_trash: Option<PathBuf> = None;
        let mut start_rename: Option<PathBuf> = None;
        let mut finish_rename: Option<(PathBuf, String)> = None;
        let mut cancel_rename = false;
        let mut focus_search = false;
        let mut scroll_to_selected = false;
        let mut to_copy: Option<PathBuf> = None;
        let mut paste = false;
        let mut new_theme: Option<usize> = None;
        let mut go_back = false;
        let mut go_forward = false;

        // ---------- Keyboard shortcuts ----------
        if !ui.ctx().egui_wants_keyboard_input() {
            let key = |k: egui::Key| ui.input(|i| i.key_pressed(k));
            let shift = ui.input(|i| i.modifiers.shift);

            let needle = self.search.to_lowercase();
            let visible: Vec<&Entry> = self
                .entries
                .iter()
                .filter(|e| {
                    (self.show_hidden || !e.is_hidden)
                        && (needle.is_empty() || e.name.to_lowercase().contains(&needle))
                })
                .collect();
            let current = visible
                .iter()
                .position(|e| Some(&e.path) == self.selected.as_ref());

            // movement
            let mut new_sel: Option<PathBuf> = None;
            if !visible.is_empty() {
                if key(egui::Key::J) {
                    let i = match current {
                        Some(i) => (i + 1).min(visible.len() - 1),
                        None => 0,
                    };
                    new_sel = Some(visible[i].path.clone());
                }
                if key(egui::Key::K) {
                    let i = match current {
                        Some(i) => i.saturating_sub(1),
                        None => 0,
                    };
                    new_sel = Some(visible[i].path.clone());
                }
                if key(egui::Key::G) {
                    if shift {
                        new_sel = Some(visible[visible.len() - 1].path.clone());
                    } else if self.pending_g {
                        new_sel = Some(visible[0].path.clone());
                        self.pending_g = false;
                    } else {
                        self.pending_g = true;
                    }
                }
            }

            // any key other than g cancels a half-typed "gg"
            let other_key = ui.input(|i| {
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key { pressed: true, key, .. } if *key != egui::Key::G)
                })
            });
            if other_key {
                self.pending_g = false;
            }

            if let Some(p) = new_sel {
                self.selected = Some(p);
                scroll_to_selected = true;
            }

            // navigation
            if key(egui::Key::H) || key(egui::Key::Backspace) {
                if let Some(parent) = self.current_dir.parent() {
                    target = Some(parent.to_path_buf());
                }
            }

            // actions on the selected item
            if let Some(sel) = &self.selected {
                if key(egui::Key::L) || key(egui::Key::Enter) {
                    if sel.is_dir() {
                        target = Some(sel.clone());
                    } else {
                        to_open = Some(sel.clone());
                    }
                }
                if key(egui::Key::X) || key(egui::Key::Delete) {
                    to_trash = Some(sel.clone());
                }
                if key(egui::Key::R) || key(egui::Key::F2) {
                    start_rename = Some(sel.clone());
                }
                if key(egui::Key::Y) {
                    to_copy = Some(sel.clone());
                }
            }

            // search, hidden toggle, theme, escape
            if key(egui::Key::Slash) {
                focus_search = true;
            }
            if key(egui::Key::P) {
                paste = true;
            }
            if key(egui::Key::Period) {
                self.show_hidden = !self.show_hidden;
            }
            if key(egui::Key::T) {
                new_theme = Some((self.theme + 1) % THEMES.len());
            }
            if key(egui::Key::Escape) {
                self.search.clear();
                self.selected = None;
            }
        }

        // Mouse side buttons and Alt+Arrow work even while typing
        ui.input(|i| {
            if i.pointer.button_pressed(egui::PointerButton::Extra1)
                || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
            {
                go_back = true;
            }
            if i.pointer.button_pressed(egui::PointerButton::Extra2)
                || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight))
            {
                go_forward = true;
            }
        });

        let theme = &THEMES[self.theme];

        // ---------- Bottom bar: tasks + metadata ----------
        egui::Panel::bottom("status").show(ui, |ui| {
            for task in &self.tasks {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(task.label.as_str());
                });
            }
            if !self.tasks.is_empty() {
                ui.separator();
            }

            let needle = self.search.to_lowercase();
            let shown = self
                .entries
                .iter()
                .filter(|e| {
                    (self.show_hidden || !e.is_hidden)
                        && (needle.is_empty() || e.name.to_lowercase().contains(&needle))
                })
                .count();

            ui.horizontal(|ui| {
                ui.weak(format!("{shown} of {} items", self.entries.len()));

                if let Some(sel) = &self.selected {
                    if let Ok(meta) = fs::metadata(sel) {
                        ui.separator();
                        if let Some(name) = sel.file_name() {
                            ui.label(name.to_string_lossy().into_owned());
                        }

                        ui.separator();
                        let kind = if meta.is_dir() {
                            "Folder".to_string()
                        } else {
                            sel.extension()
                                .map(|e| format!("{} file", e.to_string_lossy().to_uppercase()))
                                .unwrap_or_else(|| "File".to_string())
                        };
                        ui.label(kind);

                        if !meta.is_dir() {
                            ui.separator();
                            ui.label(human_size(meta.len()));
                        }

                        if let Ok(modified) = meta.modified() {
                            ui.separator();
                            let dt: chrono::DateTime<chrono::Local> = modified.into();
                            ui.label(dt.format("%Y-%m-%d %H:%M").to_string());
                        }

                        if meta.permissions().readonly() {
                            ui.separator();
                            ui.label("read-only");
                        }
                    }
                }

                if let Some(clip) = &self.clipboard {
                    ui.separator();
                    if let Some(name) = clip.file_name() {
                        ui.weak(format!("copied: {}", name.to_string_lossy()));
                    }
                }
                if self.show_hidden {
                    ui.separator();
                    ui.weak("showing hidden");
                }
            });
        });

        // ---------- Sidebar ----------
        egui::Panel::left("sidebar").default_size(190.0).show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("\u{e22e}").size(30.0).color(theme.accent));
                ui.label(egui::RichText::new("NOVAFM").strong().color(theme.accent));
            });
            ui.separator();
            for place in &self.places {
                let is_current = self.current_dir == place.path;
                let text = format!("{}  {}", place.icon, place.name);
                if ui.selectable_label(is_current, text).clicked() {
                    target = Some(place.path.clone());
                }
            }
        });

        // ---------- Main panel ----------
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.history_pos > 0, egui::Button::new("\u{f060}"))
                    .clicked()
                {
                    go_back = true;
                }
                if ui
                    .add_enabled(
                        self.history_pos + 1 < self.history.len(),
                        egui::Button::new("\u{f061}"),
                    )
                    .clicked()
                {
                    go_forward = true;
                }
                if ui.button("⬆ Up").clicked() {
                    if let Some(parent) = self.current_dir.parent() {
                        target = Some(parent.to_path_buf());
                    }
                }
                if ui.button("🏠 Home").clicked() {
                    if let Some(home) = dirs::home_dir() {
                        target = Some(home);
                    }
                }
                ui.checkbox(&mut self.show_hidden, "Hidden");

                let mut chosen = self.theme;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(format!("\u{f1fc}  {}", THEMES[self.theme].name))
                    .show_ui(ui, |ui| {
                        for (i, t) in THEMES.iter().enumerate() {
                            ui.selectable_value(&mut chosen, i, t.name);
                        }
                    });
                if chosen != self.theme {
                    new_theme = Some(chosen);
                }
            });

            // Prompt-style path bar:  $ /home/maya/projects
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("$").strong().color(theme.accent));

                let mut crumbs: Vec<&Path> = self.current_dir.ancestors().collect();
                crumbs.reverse();

                for (i, crumb) in crumbs.into_iter().enumerate() {
                    // the root crumb is already "/", so no separator after it
                    if i > 1 {
                        ui.label("/");
                    }
                    let name = match crumb.file_name() {
                        Some(n) => n.to_string_lossy().into_owned(),
                        None => crumb.display().to_string(),
                    };
                    if ui.add(egui::Button::new(name).frame(false)).clicked() {
                        target = Some(crumb.to_path_buf());
                    }
                }
            });

            if let Some(err) = &self.error {
                ui.colored_label(theme.error, format!("error: {err}"));
            }

            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(">").strong().color(theme.accent));
                let search_box = ui.add(
                    egui::TextEdit::singleline(&mut self.search).hint_text("filter..."),
                );
                if focus_search {
                    search_box.request_focus();
                }
                if ui.button("✖").clicked() {
                    self.search.clear();
                }
            });

            egui::ScrollArea::vertical().show(ui, |ui| {
                let needle = self.search.to_lowercase();

                for entry in &self.entries {
                    if !needle.is_empty() && !entry.name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if entry.is_hidden && !self.show_hidden {
                        continue;
                    }
                    if self.renaming.as_ref() == Some(&entry.path) {
                        let edit = ui.text_edit_singleline(&mut self.rename_text);
                        if edit.lost_focus() {
                            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                finish_rename =
                                    Some((entry.path.clone(), self.rename_text.clone()));
                            } else {
                                cancel_rename = true;
                            }
                        } else if !edit.has_focus() {
                            edit.request_focus();
                        }
                        continue;
                    }

                    let (icon, icon_color) = file_icon(entry);
                    let icon_color = if entry.is_dir {
                        theme.folder
                    } else if theme.dark {
                        icon_color
                    } else {
                        darken(icon_color, 0.6)
                    };
                    let is_selected = self.selected.as_ref() == Some(&entry.path);

                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let mut job = egui::text::LayoutJob::default();
                    job.append(
                        &format!("{icon}  "),
                        0.0,
                        egui::TextFormat { font_id: font.clone(), color: icon_color, ..Default::default() },
                    );
                    job.append(
                        &entry.name,
                        0.0,
                        egui::TextFormat { font_id: font, color: ui.visuals().text_color(), ..Default::default() },
                    );
                    let response = ui.selectable_label(is_selected, job);

                    if is_selected && scroll_to_selected {
                        response.scroll_to_me(None);
                    }

                    if response.clicked() {
                        clicked = Some(entry.path.clone());
                    }
                    if response.double_clicked() {
                        if entry.is_dir {
                            target = Some(entry.path.clone());
                        } else {
                            to_open = Some(entry.path.clone());
                        }
                    }
                    if response.secondary_clicked() {
                        clicked = Some(entry.path.clone());
                    }

                    response.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            if entry.is_dir {
                                target = Some(entry.path.clone());
                            } else {
                                to_open = Some(entry.path.clone());
                            }
                            ui.close();
                        }
                        if ui.button("Copy path").clicked() {
                            ui.ctx().copy_text(entry.path.display().to_string());
                            ui.close();
                        }
                        if ui.button("Rename").clicked() {
                            start_rename = Some(entry.path.clone());
                            ui.close();
                        }
                        if ui.button("Copy").clicked() {
                            to_copy = Some(entry.path.clone());
                            ui.close();
                        }
                        if ui.button("Paste here").clicked() {
                            paste = true;
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Move to Trash").clicked() {
                            to_trash = Some(entry.path.clone());
                            ui.close();
                        }
                    });
                }
            });
        });

        // ---------- Apply the recorded actions ----------
        if let Some(path) = clicked {
            self.selected = Some(path);
        }

        if let Some(path) = target {
            self.navigate(path);
        }

        if let Some(path) = to_open {
            if let Err(e) = open::that_detached(&path) {
                self.error = Some(format!("Can't open {}: {e}", path.display()));
            }
        }

        if let Some(path) = start_rename {
            self.rename_text = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.renaming = Some(path);
        }

        if cancel_rename {
            self.renaming = None;
        }

        if let Some((old_path, new_name)) = finish_rename {
            self.renaming = None;
            let new_name = new_name.trim();
            let new_path = old_path.with_file_name(new_name);

            if new_name.is_empty() || new_name.contains(['/', '\\']) {
                self.error = Some("Invalid name".to_string());
            } else if new_path == old_path {
                // nothing to do
            } else if new_path.exists() {
                self.error = Some(format!("\"{new_name}\" already exists"));
            } else {
                match fs::rename(&old_path, &new_path) {
                    Ok(()) => {
                        self.reload();
                        self.selected = Some(new_path);
                    }
                    Err(e) => {
                        self.error = Some(format!("Can't rename {}: {e}", old_path.display()));
                    }
                }
            }
        }

        if let Some(path) = to_trash {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.selected = None;
            self.spawn_task(ui.ctx(), format!("Trashing {name}"), move || {
                trash::delete(&path).map_err(|e| format!("Can't trash {}: {e}", path.display()))
            });
        }

        if let Some(path) = to_copy {
            self.clipboard = Some(path);
        }

        if paste {
            if let Some(src) = self.clipboard.clone() {
                if src.is_dir() && self.current_dir.starts_with(&src) {
                    self.error = Some("Can't paste a folder into itself".to_string());
                } else {
                    let dest = unique_dest(&self.current_dir, &src);
                    let name = src
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.spawn_task(ui.ctx(), format!("Copying {name}"), move || {
                        copy_recursive(&src, &dest)
                            .map_err(|e| format!("Copy failed ({}): {e}", src.display()))
                    });
                }
            }
        }

        if let Some(i) = new_theme {
            self.theme = i;
            apply_theme(ui.ctx(), &THEMES[i]);
        }

        if go_back {
            self.go_back();
        }
        if go_forward {
            self.go_forward();
        }
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "nerd".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/JetBrainsMonoNerdFontMono-Regular.ttf"
        ))),
    );

    // Nerd Font as a fallback for icons...
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push("nerd".to_owned());
    }

    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, t: &Theme) {
    ctx.set_visuals(if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() });
    ctx.global_style_mut(|style| {
        let v = &mut style.visuals;

        v.panel_fill = t.bg;
        v.window_fill = t.surface;
        v.extreme_bg_color = t.text_box;
        v.override_text_color = Some(t.text);
        v.hyperlink_color = t.accent;

        v.selection.bg_fill = t.surface_hi;
        v.selection.stroke = egui::Stroke::new(1.0, t.accent);

        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, t.surface_hi);
        v.widgets.inactive.weak_bg_fill = t.surface;
        v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, t.surface_hi);
        v.widgets.hovered.weak_bg_fill = t.surface_hi;
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, t.accent);
        v.widgets.active.weak_bg_fill = t.surface_hi;
        v.widgets.active.bg_stroke = egui::Stroke::new(1.0, t.accent);

        // Sharp edges everywhere
        let sharp = egui::CornerRadius::ZERO;
        v.widgets.noninteractive.corner_radius = sharp;
        v.widgets.inactive.corner_radius = sharp;
        v.widgets.hovered.corner_radius = sharp;
        v.widgets.active.corner_radius = sharp;
        v.widgets.open.corner_radius = sharp;
        v.window_corner_radius = sharp;
        v.menu_corner_radius = sharp;

        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = egui::vec2(8.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);

        // ...and monospace for all text, like a terminal
        style.text_styles.insert(egui::TextStyle::Body, egui::FontId::monospace(15.0));
        style.text_styles.insert(egui::TextStyle::Button, egui::FontId::monospace(15.0));
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::monospace(12.0));
        style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(15.0));
        style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::monospace(20.0));
    });
}

fn file_icon(entry: &Entry) -> (&'static str, egui::Color32) {
    use egui::Color32 as C;
    if entry.is_dir {
        return ("\u{f07b}", C::from_rgb(249, 226, 175));
    }
    let ext = entry
        .path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "rs" => ("\u{e7a8}", C::from_rgb(250, 179, 135)),
        "toml" | "json" | "yaml" | "yml" => ("\u{f013}", C::from_rgb(166, 173, 200)),
        "md" | "txt" => ("\u{f15c}", C::from_rgb(205, 214, 244)),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => ("\u{f1c5}", C::from_rgb(203, 166, 247)),
        "mp3" | "wav" | "flac" | "ogg" => ("\u{f1c7}", C::from_rgb(245, 194, 231)),
        "mp4" | "mkv" | "webm" => ("\u{f1c8}", C::from_rgb(243, 139, 168)),
        "zip" | "tar" | "gz" | "7z" => ("\u{f1c6}", C::from_rgb(249, 226, 175)),
        "pdf" => ("\u{f1c1}", C::from_rgb(243, 139, 168)),
        "py" | "js" | "ts" | "c" | "cpp" | "lua" | "luau" | "sh" => ("\u{f121}", C::from_rgb(166, 227, 161)),
        _ => ("\u{f15b}", C::from_rgb(147, 153, 178)),
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 650.0]),
        ..Default::default()
    };
    eframe::run_native(
        "NovaFM",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            apply_theme(&cc.egui_ctx, &THEMES[0]);
            Ok(Box::new(FileExplorer::new()))
        }),
    )
}
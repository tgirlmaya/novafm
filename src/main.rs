use eframe::egui;
use std::{fs, io, path::{Path, PathBuf}};

struct Entry {
    name: String,
    path: PathBuf,
    is_dir: bool,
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
}

fn read_entries(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        entries.push(Entry {
            name: item.file_name().to_string_lossy().into_owned(),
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

impl FileExplorer {
    fn new() -> Self {
        let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let entries = read_entries(&current_dir).unwrap_or_default();
        Self { 
            current_dir, 
            entries, 
            error: None, 
            selected: None, 
            search: String::new(),
            renaming: None,
            rename_text: String::new(),
            pending_g: false,
        }
    }
    fn navigate(&mut self, path: PathBuf) {
        match read_entries(&path) {
            Ok(entries) => {
                self.current_dir = path;
                self.entries = entries;
                self.error = None;
                self.selected = None;
                self.search.clear();
                self.renaming = None;
            }
            Err(e) => {
                self.error = Some(format!("Can't open {}: {e}", path.display()));
            }
        }
    }
}

impl eframe::App for FileExplorer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let mut target: Option<PathBuf> = None;
        let mut clicked: Option<PathBuf> = None;
        let mut to_open: Option<PathBuf> = None;
        let mut to_trash: Option<PathBuf> = None;
        let mut start_rename: Option<PathBuf> = None;
        let mut finish_rename: Option<(PathBuf, String)> = None;
        let mut cancel_rename = false;
        let mut focus_search = false;
        let mut scroll_to_selected = false;

                if !ui.ctx().egui_wants_keyboard_input() {
            let key = |k: egui::Key| ui.input(|i| i.key_pressed(k));
            let shift = ui.input(|i| i.modifiers.shift);

            let needle = self.search.to_lowercase();
            let visible: Vec<&Entry> = self
                .entries
                .iter()
                .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
                .collect();
            let current = visible
                .iter()
                .position(|e| Some(&e.path) == self.selected.as_ref());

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

            if key(egui::Key::H) || key(egui::Key::Backspace) {
                if let Some(parent) = self.current_dir.parent() {
                    target = Some(parent.to_path_buf());
                }
            }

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
            }

            if key(egui::Key::Slash) {
                focus_search = true;
            }
            if key(egui::Key::Escape) {
                self.search.clear();
                self.selected = None;
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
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
            });

            ui.horizontal_wrapped(|ui| {
                let mut crumbs: Vec<&Path> = self.current_dir.ancestors().collect();
                crumbs.reverse();

                for (i, crumb) in crumbs.into_iter().enumerate() {
                    if i > 0 {
                        ui.label("›");
                    }
                    let name = match crumb.file_name() {
                        Some(n) => n.to_string_lossy().into_owned(),
                        None => crumb.display().to_string(),
                    };
                    if ui.button(name).clicked() {
                        target = Some(crumb.to_path_buf());
                    }
                }
            });

            if let Some(err) = &self.error {
                ui.colored_label(egui::Color32::RED, err);
            }

            ui.horizontal(|ui| {
                ui.label("🔍");
                let search_box = ui.text_edit_singleline(&mut self.search);
                if focus_search {
                    search_box.request_focus();
                }
                if ui.button("X").clicked() {
                    self.search.clear();
                }
            });

            egui::ScrollArea::vertical().show(ui, |ui| {
                let needle = self.search.to_lowercase();
                
                for entry in &self.entries {
                    if !needle.is_empty() && !entry.name.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if self.renaming.as_ref() == Some(&entry.path) {
                        let edit = ui.text_edit_singleline(&mut self.rename_text);
                        if edit.lost_focus() {
                            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                finish_rename = Some((entry.path.clone(), self.rename_text.clone()));
                            } else {
                                cancel_rename = true
                            }
                        } else if !edit.has_focus() {
                            edit.request_focus();
                        }
                        continue;
                    }
                    let icon = if entry.is_dir { "\u{f07b}" } else { "\u{f15b}" };
                    let is_selected = self.selected.as_ref() == Some(&entry.path);
                    let response = ui.selectable_label(is_selected, format!("{icon} {}", entry.name));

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
                        ui.separator();
                        if ui.button("Move to Trash").clicked() {
                            to_trash = Some(entry.path.clone());
                            ui.close();
                        }
                    });
                }
            });
        });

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
                        let dir = self.current_dir.clone();
                        self.navigate(dir);
                        self.selected = Some(new_path);
                    }
                    Err(e) => {
                        self.error = Some(format!("Can't rename {}: {e}", old_path.display()));
                    }
                }
            }
        }

        if let Some(path) = to_trash {
            match trash::delete(&path) {
                Ok(()) => {
                    let dir = self.current_dir.clone();
                    self.navigate(dir);
                }
                Err(e) => {
                    self.error = Some(format!("Can't trash {}: {e}", path.display()));
                }
            }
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

    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().push("nerd".to_owned());
    }

    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result {
    eframe::run_native(
        "NovaFM",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(FileExplorer::new()))
        }),
    )
}
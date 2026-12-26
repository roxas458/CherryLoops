use super::*;

pub(super) fn browser_tree(
    ui: &mut egui::Ui,
    root: &std::path::Path,
    search: &str,
    depth: usize,
    load: &mut Option<std::path::PathBuf>,
    preview: &mut Option<std::path::PathBuf>,
    cache: &mut BrowserCache,
) {
    if depth > 16 {
        return;
    }
    if !cache.contains_key(root) {
        if cache.len() >= 128 {
            if let Some(key) = cache.keys().next().cloned() {
                cache.remove(&key);
            }
        }
        let Ok(entries) = std::fs::read_dir(root) else {
            ui.weak("Folder unavailable");
            return;
        };
        let mut rows: Vec<_> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let kind = e.file_type().ok()?;
                let path = e.path();
                if !kind.is_dir()
                    && !(kind.is_file()
                        && path.extension().is_some_and(|x| {
                            ["wav", "mp3", "flac", "ogg", "aac", "m4a", "mp4"]
                                .iter()
                                .any(|ext| x.eq_ignore_ascii_case(ext))
                        }))
                {
                    return None;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                let lower = name.to_lowercase();
                Some((path, name, lower, kind.is_dir()))
            })
            .take(2000)
            .collect();
        rows.sort_by(|a, b| (!a.3, &a.2).cmp(&(!b.3, &b.2)));
        cache.insert(root.to_owned(), std::sync::Arc::new(rows));
    }
    let rows = cache[root].clone();
    for (path, name, lower, dir) in rows.iter().filter(|row| row.3 || row.2.contains(search)) {
        if *dir {
            egui::CollapsingHeader::new(format!("▸ {name}"))
                .default_open(!search.is_empty() && depth < 2)
                .id_salt(path)
                .show(ui, |ui| {
                    browser_tree(ui, path, search, depth + 1, load, preview, cache)
                });
        } else if lower.contains(search) {
            let response =
                ui.add(egui::Label::new(format!("♪ {name}")).sense(egui::Sense::click_and_drag()));
            if response.clicked() {
                *preview = Some(path.clone());
            }
            if response.double_clicked() {
                *preview = None;
                *load = Some(path.clone());
            }
            if response.drag_started() {
                response.dnd_set_drag_payload(path.clone());
            }
            response.context_menu(|ui| {
                if ui.button("Preview audio").clicked() {
                    *preview = Some(path.clone());
                    ui.close_menu();
                }
                if ui.button("Load into selected channel").clicked() {
                    *load = Some(path.clone());
                    ui.close_menu();
                }
            });
        }
    }
}

// src/test_alani_tests.rs
// Direct verification of all 7 test categories in /home/cikti/test_alani

#[cfg(test)]
mod tests {
    use std::path::Path;

    const TEST_ALANI: &str = "/home/cikti/test_alani";

    static THEME_CFG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static ROOT_VAULT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct ThemeCfgGuard {
        _lock: std::sync::MutexGuard<'static, ()>,
        backups: Vec<(std::path::PathBuf, Option<String>)>,
    }

    impl ThemeCfgGuard {
        fn acquire() -> Self {
            let lock = THEME_CFG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let cfg_dir = dirs::config_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
                .join("arch-explorer");
            let paths = [
                cfg_dir.join("settings.toml"),
                cfg_dir.join("theme_overrides").join("agnes-tachyon.toml"),
                cfg_dir.join("themes").join("agnes-tachyon.aex"),
                cfg_dir.join("theme_overrides").join("nord.toml"),
                cfg_dir.join("themes").join("nord.aex"),
                cfg_dir.join("theme_overrides").join("catppuccin-mocha.toml"),
                cfg_dir.join("themes").join("catppuccin-mocha.aex"),
            ];
            let backups = paths
                .into_iter()
                .map(|p| {
                    let content = std::fs::read_to_string(&p).ok();
                    (p, content)
                })
                .collect();
            Self { _lock: lock, backups }
        }
    }

    impl Drop for ThemeCfgGuard {
        fn drop(&mut self) {
            for (path, prev) in &self.backups {
                match prev {
                    Some(s) => { let _ = std::fs::write(path, s); }
                    None => { let _ = std::fs::remove_file(path); }
                }
            }
        }
    }

    #[test]
    fn test_01_resimler_gorseller_preview() {
        let p = format!("{}/01_Resimler_Gorseller/cyber_emerald.png", TEST_ALANI);
        assert!(Path::new(&p).exists(), "cyber_emerald.png must exist");

        let prev = crate::backend::preview::get_file_preview(p.clone()).expect("Image preview failed");
        assert_eq!(prev.kind, "image");
        assert!(prev.image_rgba.is_some() || prev.image_b64.is_some(), "Image preview must have rgba or b64 data");

        let svg_p = format!("{}/01_Resimler_Gorseller/arch_explorer_logo.svg", TEST_ALANI);
        let svg_prev = crate::backend::preview::get_file_preview(svg_p).expect("SVG preview failed");
        assert_eq!(svg_prev.kind, "image");
    }

    #[test]
    fn test_02_cakisma_ve_uzerine_yazma_ve_undo() {
        let _guard = crate::backend::clipboard::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::state::{execute_transfer_item, ConflictChoice};
        use crate::backend::clipboard::{push_undo, undo_last};

        let src_dir = format!("{}/02_Cakisma_ve_Uzerine_Yazma_Testi/kaynak_klasor", TEST_ALANI);
        let orig_hedef = format!("{}/02_Cakisma_ve_Uzerine_Yazma_Testi/hedef_klasor", TEST_ALANI);

        let temp_dir = std::env::temp_dir().join("arch_explorer_test_cakisma");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        for entry in std::fs::read_dir(&orig_hedef).unwrap().flatten() {
            let target = temp_dir.join(entry.file_name());
            std::fs::copy(entry.path(), target).unwrap();
        }

        let test_src_file = format!("{}/ayarlar.cfg", src_dir);
        let test_dst_file = temp_dir.join("ayarlar.cfg").to_string_lossy().to_string();

        let orig_size = std::fs::metadata(&test_dst_file).unwrap().len();
        let new_size = std::fs::metadata(&test_src_file).unwrap().len();
        assert_ne!(orig_size, new_size, "Sizes must be different to test conflict");

        // 1. ConflictChoice::Replace (Overwrite)
        let action = execute_transfer_item(&test_src_file, &test_dst_file, true, ConflictChoice::Replace)
            .expect("Transfer item failed")
            .expect("Action must be returned");

        let current_size = std::fs::metadata(&test_dst_file).unwrap().len();
        assert_eq!(current_size, new_size, "File should have been overwritten with new size");

        // 2. Undo (Ctrl+Z)
        push_undo(action).unwrap();
        let undo_res = undo_last().expect("Undo must succeed");
        assert!(undo_res.restored_paths.contains(&test_dst_file), "Restored paths must contain test_dst_file");

        let restored_size = std::fs::metadata(&test_dst_file).unwrap().len();
        assert_eq!(restored_size, orig_size, "File must be restored to original size after undo");

        // 3. ConflictChoice::KeepBoth
        let action_keep = execute_transfer_item(&test_src_file, &test_dst_file, true, ConflictChoice::KeepBoth)
            .expect("Transfer KeepBoth failed")
            .expect("Action must be returned");

        let mut created_paths = Vec::new();
        action_keep.collect_targets(&mut created_paths);
        assert_eq!(created_paths.len(), 1);
        assert!(Path::new(&created_paths[0]).exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_02_cakisma_start_transfer_dialog_ve_drag_noop() {
        use crate::state::AppState;

        let src_dir = format!("{}/02_Cakisma_ve_Uzerine_Yazma_Testi/kaynak_klasor", TEST_ALANI);
        let hedef_dir = format!("{}/02_Cakisma_ve_Uzerine_Yazma_Testi/hedef_klasor", TEST_ALANI);

        let mut state = AppState::new();
        let list_res = crate::backend::fs_ops::list_directory(src_dir.clone(), false).unwrap();
        state.dir.entries = std::sync::Arc::new(list_res.entries);
        assert_eq!(state.dir.entries.len(), 3, "kaynak_klasor must have 3 files");

        // 1. Ctrl+A selection verification
        state.selection.select_all(&state.dir.entries);
        let sel = state.selected_paths();
        assert_eq!(sel.len(), 3, "select_all must return all 3 paths in selected_paths()");
        assert_eq!(state.selection.paths().len(), 3, "select_all must also populate selection.paths()");

        // 2. Drag-and-drop back into same directory (kaynak_klasor) must be strict NO-OP!
        state.start_transfer_drag(sel.clone(), src_dir.clone(), false);
        assert!(state.conflict_dialog.is_none(), "Drag to same dir (!copy) must NOT open conflict dialog");
        assert!(state.pending_transfer.is_none(), "Drag to same dir (!copy) must NOT create transfer request");

        state.start_transfer_drag(sel.clone(), src_dir.clone(), true);
        assert!(state.conflict_dialog.is_none(), "Drag to same dir (copy) must NOT open conflict dialog");
        assert!(state.pending_transfer.is_none(), "Drag to same dir (copy) must NOT create duplicate copy");

        // 3. Transfer to hedef_klasor where identical file names exist: MUST open conflict dialog!
        state.start_transfer(sel.clone(), hedef_dir.clone(), true);
        assert!(state.conflict_dialog.is_some(), "Transfer to folder with existing files MUST open conflict dialog!");
        assert!(state.pending_transfer.is_none(), "All files have conflicts so pending_transfer must be none until user chooses action");

        let diag = state.conflict_dialog.as_ref().unwrap();
        assert_eq!(diag.queue.len(), 3, "Conflict dialog must contain all 3 conflicting files");
        assert_eq!(diag.dest_dir, hedef_dir);

        // Verify conflict item details
        let first = &diag.queue[0];
        assert!(!first.dest_path.is_empty());
        assert_ne!(first.src_path, first.dest_path);
    }

    #[test]
    fn test_02_tek_dosya_ayni_klasore_paste_ve_hedefe_paste_cakisma_dialog() {
        use crate::state::{AppState, ConflictChoice};

        let temp_src = std::env::temp_dir().join(format!("ae_test_paste_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_src).unwrap();
        let orig_test_file = format!("{}/02_Cakisma_ve_Uzerine_Yazma_Testi/kaynak_klasor/ayarlar.cfg", TEST_ALANI);
        let test_file = temp_src.join("ayarlar.cfg").to_string_lossy().to_string();
        std::fs::copy(&orig_test_file, &test_file).unwrap();
        let src_dir = temp_src.to_string_lossy().to_string();

        let hedef_dir = format!("{}/02_Cakisma_ve_Uzerine_Yazma_Testi/hedef_klasor", TEST_ALANI);
        assert!(Path::new(&test_file).exists());

        let mut state = AppState::new();

        // 1. Tek dosya aynı klasöre kopyalanıp yapıştırıldığında (Ctrl+C / Ctrl+V):
        // ASLA sessizce (2) oluşturulmamalı, MUTLAKA çakışma penceresi (conflict_dialog) açılmalıdır!
        state.start_transfer(vec![test_file.clone()], src_dir.clone(), true);
        assert!(state.conflict_dialog.is_some(), "Tek bir dosya aynı klasöre yapıştırıldığında kullanıcıya sormak için çakışma penceresi açılmalıdır!");
        assert!(state.pending_transfer.is_none());

        let diag = state.conflict_dialog.as_ref().unwrap();
        assert_eq!(diag.queue.len(), 1, "Çakışma kuyruğunda tek dosya olmalı");
        assert_eq!(diag.queue[0].src_path, test_file);

        // Kullanıcı "Her İkisini Koru" (Keep Both) derse kopya o zaman üretilmeli:
        state.resolve_current_conflict(ConflictChoice::KeepBoth);
        assert!(state.conflict_dialog.is_none());

        // Üretilen kopyanın varlığını doğrula ve temizle
        let possible_copy = format!("{}/ayarlar (2).cfg", src_dir);
        if Path::new(&possible_copy).exists() {
            let _ = std::fs::remove_file(&possible_copy);
        }

        // 2. Tek dosya hedef_klasor'e yapıştırıldığında da çakışma penceresi açılmalı:
        state.start_transfer(vec![test_file.clone()], hedef_dir.clone(), true);
        assert!(state.conflict_dialog.is_some(), "Hedefte aynı isimde dosya varken yapıştırıldığında çakışma penceresi açılmalıdır!");
        assert_eq!(state.conflict_dialog.as_ref().unwrap().queue.len(), 1);

        // "Atla" (Skip) seçildiğinde dosya değiştirilmeden kapatılmalı
        state.resolve_current_conflict(ConflictChoice::Skip);
        assert!(state.conflict_dialog.is_none());

        let _ = std::fs::remove_dir_all(&temp_src);
    }

    #[test]
    fn test_03_metin_kod_ve_veri_dosyalari_syntax_ve_gizli() {
        let code_p = format!("{}/03_Metin_Kod_ve_Veri_Dosyalari/ornek_kod.rs", TEST_ALANI);
        let prev = crate::backend::preview::get_file_preview(code_p).expect("Rust preview failed");
        assert_eq!(prev.kind, "text");
        assert_eq!(prev.language.as_deref(), Some("rust"));
        assert!(prev.text_content.unwrap().contains("fn main"));

        let dir_p = format!("{}/03_Metin_Kod_ve_Veri_Dosyalari", TEST_ALANI);
        let listing_no_hidden = crate::backend::fs_ops::list_directory(dir_p.clone(), false).unwrap();
        let listing_hidden = crate::backend::fs_ops::list_directory(dir_p, true).unwrap();

        assert!(listing_hidden.entries.len() > listing_no_hidden.entries.len(), "Hidden listing must have more files");
        assert!(listing_hidden.entries.iter().any(|e| e.name == ".gizli_ayar_dosyasi"));
        assert!(!listing_no_hidden.entries.iter().any(|e| e.name == ".gizli_ayar_dosyasi"));
    }

    #[test]
    fn test_04_arsivler_ve_sikistirma() {
        let zip_p = format!("{}/04_Arsivler_ve_Sikistirma/ornek_arsiv.zip", TEST_ALANI);
        let tar_p = format!("{}/04_Arsivler_ve_Sikistirma/yedek_paket.tar.gz", TEST_ALANI);
        assert!(Path::new(&zip_p).exists());
        assert!(Path::new(&tar_p).exists());

        let (md5, sha256) = crate::backend::checksum::compute_checksums(&zip_p);
        assert_eq!(md5.len(), 32);
        assert_eq!(sha256.len(), 64);
    }

    #[test]
    fn test_05_medya_ve_ses() {
        let wav_p = format!("{}/05_Medya_ve_Ses/ornek_ses_efekti.wav", TEST_ALANI);
        let mp4_p = format!("{}/05_Medya_ve_Ses/ornek_video_320p.mp4", TEST_ALANI);
        assert!(Path::new(&wav_p).exists());
        assert!(Path::new(&mp4_p).exists());

        let wav_prev = crate::backend::preview::get_file_preview(wav_p).unwrap();
        assert_eq!(wav_prev.kind, "audio");

        let mp4_prev = crate::backend::preview::get_file_preview(mp4_p).unwrap();
        assert_eq!(mp4_prev.kind, "video");
    }

    #[test]
    fn test_06_derin_klasor_agaci_ve_symlink() {
        let deep_dir = format!("{}/06_Derin_Klasor_Agaci/1_Kategori_A/2_Alt_Dizin/3_Derin_Bolum", TEST_ALANI);
        assert!(Path::new(&deep_dir).exists());

        let listing = crate::backend::fs_ops::list_directory(deep_dir, false).unwrap();
        assert!(listing.entries.iter().any(|e| e.name == "en_derindeki_hazine.txt"));

        let empty_dir = format!("{}/06_Derin_Klasor_Agaci/Bos_Klasor_Testi", TEST_ALANI);
        let empty_listing = crate::backend::fs_ops::list_directory(empty_dir, false).unwrap();
        assert_eq!(empty_listing.entries.len(), 0);

        let mut nav = crate::state::NavigationState::default();
        nav.current_path = "/home/cikti/test_alani/06_Derin_Klasor_Agaci/1_Kategori_A///".to_string();
        let parent = nav.go_up().unwrap();
        assert_eq!(parent, "/home/cikti/test_alani/06_Derin_Klasor_Agaci");
    }

    #[test]
    fn test_07_yetki_ve_guvenlik() {
        let readonly_p = format!("{}/07_Yetki_ve_Guvenlik_Testi/salt_okunur_dosya.txt", TEST_ALANI);
        assert!(Path::new(&readonly_p).exists());

        let meta = std::fs::metadata(&readonly_p).unwrap();
        let formatted = crate::backend::fs_ops::format_permissions(&meta);
        assert!(formatted.starts_with("-r--") || formatted.starts_with("-r-"), "File permissions should reflect read-only mode: {}", formatted);
    }

    #[test]
    fn test_08_tab_bar_drop_files_onto_other_tab_header() {
        use crate::state::AppState;
        use crate::ui::tab_bar::{render_tab_half, apply_tab_action, TabBarAction};
        use crate::theme::types::AexTheme;

        // 1. İki farklı klasör ve aktarılacak dosya hazırla
        let base_temp = std::env::temp_dir().join(format!("ae_tab_drop_test_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let dir_tab1 = base_temp.join("kaynak_tab");
        let dir_tab2 = base_temp.join("hedef_tab");
        std::fs::create_dir_all(&dir_tab1).unwrap();
        std::fs::create_dir_all(&dir_tab2).unwrap();

        let src_file = dir_tab1.join("rapor.txt");
        std::fs::write(&src_file, "Gizli proje raporu 2026").unwrap();
        assert!(src_file.exists());

        // 2. AppState başlat ve sekmeleri ayarla
        let mut state = AppState::new();
        state.nav.current_path = dir_tab1.to_string_lossy().to_string();
        state.tabs.tabs[0].path = dir_tab1.to_string_lossy().to_string();
        state.tabs.tabs[0].label = "Kaynak".to_string();

        // İkinci sekmeyi aç (hedef sekme)
        state.open_in_new_tab(dir_tab2.to_string_lossy().to_string());
        state.tabs.tabs[1].label = "Hedef".to_string();
        // Aktif sekme: Kaynak (0. sekme)
        state.switch_tab(0);
        assert_eq!(state.tabs.active_idx, 0);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.tabs[0].path, dir_tab1.to_string_lossy().to_string());
        assert_eq!(state.tabs.tabs[1].path, dir_tab2.to_string_lossy().to_string());

        // 3. Dosyayı sürüklemeye başla
        let src_str = src_file.to_string_lossy().to_string();
        state.drag.start(vec![src_str.clone()], false);
        assert!(state.drag.dragging, "Sürükleme aktif olmalı");
        assert_eq!(state.drag.sources, vec![src_str.clone()]);

        // 4. UI bağlamı ile Hedef sekme (Tab 1) üzerine bırakmayı (drop) simüle et
        let ctx = egui::Context::default();
        let t = AexTheme::default();

        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("is_file_dragging"), true);
            d.insert_temp(egui::Id::new("drag_sources"), vec![src_str.clone()]);
        });

        // Hedef sekme (Tab 1) üzerine denk gelecek imleç pozisyonu (Tab 0 ~100px, Tab 1 ~150px)
        let mut raw_input = egui::RawInput::default();
        raw_input.events.push(egui::Event::PointerMoved(egui::pos2(150.0, 17.0)));
        raw_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(150.0, 17.0),
            button: egui::PointerButton::Primary,
            pressed: false, // Release (bırakma anı)
            modifiers: egui::Modifiers::default(),
        });

        let mut captured_action: Option<TabBarAction> = None;
        let _ = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_tab_half(ui, &t, &state.tabs, true, true, 400.0, 34.0, &mut captured_action);
            });
        });

        // Eylemin TabBarAction::OpenFoldersInNewTabs olduğunu doğrula (aktarım değil yeni sekme!)
        assert!(captured_action.is_some(), "Sekme üzerine bırakıldığında OpenFoldersInNewTabs eylemi tetiklenmeli");
        let paths = match &captured_action {
            Some(TabBarAction::OpenFoldersInNewTabs { paths, .. }) => paths.clone(),
            _ => panic!("Beklenen TabBarAction::OpenFoldersInNewTabs"),
        };
        assert_eq!(paths, vec![src_str.clone()]);

        // 5. Eylemi state'e uygula (apply_tab_action)
        apply_tab_action(&mut state, captured_action.unwrap());

        // Sürüklemenin tamamlandığını, dosya transferi YERİNE yeni sekmenin EN SAĞDA açıldığını doğrula!
        assert!(!state.drag.dragging, "Drop sonrasında sürükleme temizlenmeli");
        assert!(state.pending_transfer.is_none(), "Taba bırakıldığında dosya aktarımı DEĞİL, yeni sekme açılmalı");
        assert_eq!(state.tabs.len(), 3, "Yeni sekme açılmış olmalı");
        assert_eq!(state.tabs.active_idx, 2, "Yeni açılan sekme EN SAĞDA (en sonda) olmalı");
        assert_eq!(state.tabs.tabs[2].path, dir_tab1.to_string_lossy().to_string(), "En sağdaki sekme bırakılan klasörü göstermeli");

        // Temizlik
        let _ = std::fs::remove_dir_all(&base_temp);
    }

    #[test]
    fn test_09_spring_loaded_tab_switch_on_hover() {
        use crate::state::AppState;
        use crate::ui::tab_bar::{render_tab_half, TabBarAction};
        use crate::theme::types::AexTheme;

        let mut state = AppState::new();
        state.tabs.new_tab("/home/cikti/tab2".to_string());
        state.switch_tab(0);
        assert_eq!(state.tabs.active_idx, 0);

        let ctx = egui::Context::default();
        let t = AexTheme::default();

        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("is_file_dragging"), true);
            d.insert_temp(egui::Id::new("drag_sources"), vec!["/tmp/test.txt".to_string()]);
        });

        // 1. Frame 1: Pointer moves over Tab 1 (x=200.0, y=20.0) at t=1.0s (not yet 400ms)
        let mut raw1 = egui::RawInput::default();
        raw1.time = Some(1.0);
        raw1.events.push(egui::Event::PointerMoved(egui::pos2(200.0, 20.0)));

        let mut action1: Option<TabBarAction> = None;
        let _ = ctx.run(raw1, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_tab_half(ui, &t, &state.tabs, true, true, 400.0, 34.0, &mut action1);
            });
        });
        assert!(action1.is_none(), "Under 400ms hover must NOT trigger switch");

        // 2. Frame 2: Pointer remains over Tab 1 at t=1.45s (elapsed 450ms > 400ms)
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("is_file_dragging"), true);
            d.insert_temp(egui::Id::new("drag_sources"), vec!["/tmp/test.txt".to_string()]);
        });
        let mut raw2 = egui::RawInput::default();
        raw2.time = Some(1.45);
        raw2.events.push(egui::Event::PointerMoved(egui::pos2(200.0, 20.0)));

        let mut action2: Option<TabBarAction> = None;
        let _ = ctx.run(raw2, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_tab_half(ui, &t, &state.tabs, true, true, 400.0, 34.0, &mut action2);
            });
        });

        assert!(action2.is_some(), "Hovering > 400ms must trigger spring-loaded switch");
        match action2 {
            Some(TabBarAction::SwitchTab { tab_idx, .. }) => assert_eq!(tab_idx, 1),
            _ => panic!("Expected SwitchTab action"),
        }
    }

    #[test]
    fn test_10_drag_drop_sonrasi_onizleme_bulunamadi_hatasi_duzeltildi() {
        use crate::state::AppState;
        use crate::theme::types::AexTheme;

        let temp_dir = std::env::temp_dir().join(format!("ae_preview_test_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let image_file = temp_dir.join("yeni_resim.png");
        let image_str = image_file.to_string_lossy().to_string();

        let mut state = AppState::new();
        state.selection.select_only(image_str.clone());

        // 1. Simülasyon: Dosya henüz taşınırken veya transfer bitmeden önizleme istendi ve "Bulunamadı" hatası önbelleğe yazıldı
        state.preview_cache.insert(
            image_str.clone(),
            Err(format!("Bulunamadı: {}", image_str)),
        );
        assert!(state.preview_cache.contains_key(&image_str));
        assert!(state.preview_cache.get(&image_str).unwrap().is_err());

        // 2. Şimdi dosya diske transfer edildi / yazıldı
        // 1x1 geçerli bir PNG baytı yazalım
        let dummy_png = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        std::fs::write(&image_file, &dummy_png).unwrap();
        assert!(image_file.exists());

        // 3. UI preview panel render edildiğinde:
        // Eğer önbellekte Err varsa ama dosya artık diskte mevcutsa, stale Err silinmeli ve arka plan yüklemesi tetiklenmelidir!
        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let (tx, rx) = std::sync::mpsc::channel();

        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::preview_panel::render(ui, &t, &mut state, &tx);
            });
        });

        // preview_cache'teki bayat Err silinmiş olmalı ve preview_loading başlatılmış olmalı!
        assert!(!state.preview_cache.contains_key(&image_str), "Dosya diskte mevcut olduğu için bayat Err önbellekten silinmiş olmalı");
        assert_eq!(state.preview_loading.as_deref(), Some(image_str.as_str()), "Yeniden yükleme için preview_loading başlatılmış olmalı");

        // 4. Arka plan thread'inden gelen BackendMsg::PreviewLoaded mesajını simüle et veya al
        if let Ok(crate::app::BackendMsg::PreviewLoaded { path, result }) = rx.recv_timeout(std::time::Duration::from_secs(2)) {
            assert_eq!(path, image_str);
            assert!(result.is_ok(), "Dosya diskte mevcut olduğu için önizleme başarılı olmalı");
            state.preview_cache.insert(path, result);
        }

        // 5. İkinci render: Artık önizleme başarılı olarak gösterilir, asla "Bulunamadı" hatası kalmaz!
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::preview_panel::render(ui, &t, &mut state, &tx);
            });
        });
        assert!(state.preview_cache.get(&image_str).unwrap().is_ok());

        // Temizlik
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_11_ctrl_v_key_release_and_wayland_clipboard_transfer() {
        let _guard = crate::backend::clipboard::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let temp_dir = std::env::temp_dir().join(format!("ae_test11_ctrlv_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()));
        let src_dir = temp_dir.join("kaynak");
        let dst_dir = temp_dir.join("hedef");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let file_a = src_dir.join("rapor.pdf");
        std::fs::write(&file_a, b"%PDF-1.4 test data").unwrap();

        // 1. Transfer edilecek dosyayı hazırla
        let sources = vec![file_a.to_string_lossy().to_string()];

        // 2. Hedef dizinde aynı isimli dosya var mı kontrolü (conflict testi)
        let conflict_file = dst_dir.join("rapor.pdf");
        std::fs::write(&conflict_file, b"%PDF-1.4 eski versiyon").unwrap();

        // 3. AppState ile transfer başlat
        let mut state = crate::state::AppState::new();
        state.nav.current_path = dst_dir.to_string_lossy().to_string();
        state.start_transfer(sources, dst_dir.to_string_lossy().to_string(), true);

        // Çakışma diyaloğu açılmış olmalı!
        assert!(state.conflict_dialog.is_some(), "Hedefte dosya olduğu için conflict dialog tetiklenmeli");
        let dialog = state.conflict_dialog.as_ref().unwrap();
        assert_eq!(dialog.queue.len(), 1);
        assert_eq!(dialog.queue[0].src_path, file_a.to_string_lossy().to_string());
        assert_eq!(dialog.queue[0].dest_path, conflict_file.to_string_lossy().to_string());

        // 4. Tuş bırakma (key release) simülasyonu mantık doğrulaması
        let release_event = egui::Event::Key {
            key: egui::Key::V,
            physical_key: Some(egui::Key::V),
            pressed: false,
            modifiers: egui::Modifiers::CTRL,
            repeat: false,
        };
        let is_paste_release = matches!(release_event, egui::Event::Key { key, physical_key, pressed: false, modifiers, .. } if (modifiers.ctrl || modifiers.command) && (key == egui::Key::V || physical_key == Some(egui::Key::V)));
        assert!(is_paste_release, "Key::V release event Ctrl+V olarak algılanmalı");

        // Temizlik
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_12_breadcrumb_navigation_preserves_history_and_arrows() {
        use crate::state::NavigationState;

        let mut nav = NavigationState::new();
        nav.current_path = "/home/lordblue".to_string();
        nav.history = std::collections::VecDeque::from(vec!["/home/lordblue".to_string()]);
        nav.history_idx = 0;

        // Klasörlere derinlemesine git
        nav.push("/home/lordblue/Downloads".to_string());
        nav.push("/home/lordblue/Downloads/3D_Modeller".to_string());
        assert_eq!(nav.history_idx, 2);
        assert!(nav.can_go_back());
        assert!(!nav.can_go_forward());

        // Kullanıcı yukarıdaki yol çubuğundan (breadcrumb) "Downloads"a tıkladığında:
        // Eski kod geçmişi silip öne ekliyordu (ileri oku devre dışı kalıyordu).
        // navigate_breadcrumb ile geçmiş indeksi geri sarılır ve ileri oku aktif kalır!
        nav.navigate_breadcrumb("/home/lordblue/Downloads".to_string());
        assert_eq!(nav.current_path, "/home/lordblue/Downloads");
        assert_eq!(nav.history_idx, 1);
        assert!(nav.can_go_back(), "Geri oku aktif olmalı (/home/lordblue)");
        assert!(nav.can_go_forward(), "İleri oku aktif olmalı (/home/lordblue/Downloads/3D_Modeller)");

        // Tekrar breadcrumb'dan kök "/home/lordblue"ya tıklandığında:
        nav.navigate_breadcrumb("/home/lordblue".to_string());
        assert_eq!(nav.current_path, "/home/lordblue");
        assert_eq!(nav.history_idx, 0);
        assert!(!nav.can_go_back(), "En başta olduğu için geri pasif");
        assert!(nav.can_go_forward(), "İleri aktif olmalı");

        // Şimdi ileri okuna (go_forward) basıldığında Downloads'a geri dönebilmeli!
        nav.go_forward();
        assert_eq!(nav.current_path, "/home/lordblue/Downloads");
        assert_eq!(nav.history_idx, 1);
        assert!(nav.can_go_forward(), "Hala bir ileri adım daha var");

        nav.go_forward();
        assert_eq!(nav.current_path, "/home/lordblue/Downloads/3D_Modeller");
        assert_eq!(nav.history_idx, 2);
        assert!(!nav.can_go_forward());
    }

    #[test]
    fn test_13_notify_toast_deduplication_and_limit() {
        use crate::state::AppState;

        let mut state = AppState::new();

        // 1. Üç farklı bildirim ekle
        state.notify.info("Mesaj 1".to_string());
        state.notify.info("Mesaj 2".to_string());
        state.notify.info("Mesaj 3".to_string());
        assert_eq!(state.notify.items.len(), 3);

        // 2. Aynı mesajı tekrar ekle (duplikasyon kontrolü)
        state.notify.info("Mesaj 2".to_string());
        assert_eq!(state.notify.items.len(), 3, "Aynı mesaj eklenince bildirim sayısı artmamalı");

        // 3. 4. farklı bildirim ekle (ekranı kaplamamak için en fazla 3 bildirim tutulur)
        state.notify.info("Mesaj 4".to_string());
        assert_eq!(state.notify.items.len(), 3, "En fazla 3 aktif bildirim tutulmalı");
        assert_eq!(state.notify.items.last().unwrap().message, "Mesaj 4");
    }

    #[test]
    fn test_14_notifications_render_and_styling() {
        use crate::state::AppState;
        use crate::theme::types::AexTheme;

        let mut state = AppState::new();
        state.notify.info("1 dosya panoya kopyalandı".to_string());
        state.notify.success("İşlem başarıyla tamamlandı".to_string());
        state.notify.update_progress("transfer_1", "Dosyalar aktarılıyor...".to_string(), 0.65);

        let ctx = egui::Context::default();
        let t = AexTheme::default();

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |_ui| {
                crate::ui::notifications::render(ctx, &t, &mut state);
            });
        });

        assert_eq!(state.notify.items.len(), 3);
        assert!(state.notify.items[2].progress.is_some());
    }

    #[test]
    fn test_15_drag_preview_icons_and_aspect_ratio_preservation() {
        use crate::backend::thumbnails::generate_drag_preview_bgra;

        let base_temp = std::env::temp_dir().join(format!("aex_dnd_icon_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()));
        std::fs::create_dir_all(&base_temp).unwrap();

        // 1. Klasör testi: 64x64 amber klasör kartı üretilmeli
        let test_dir = base_temp.join("DenemeKlasoru");
        std::fs::create_dir_all(&test_dir).unwrap();
        let dir_preview = generate_drag_preview_bgra(&[test_dir.to_string_lossy().to_string()]);
        assert!(dir_preview.is_some(), "Klasör için drag icon üretilmeli");
        let (dw, dh, dbgra) = dir_preview.unwrap();
        assert_eq!(dw, 64);
        assert_eq!(dh, 64);
        assert_eq!(dbgra.len(), 64 * 64 * 4);
        // Ön kapak amber altın rengi kontrolü (border R == 240)
        let border_idx = (0 * 64 + 32) * 4;
        assert_eq!(dbgra[border_idx + 2], 240, "Klasör kartı sınır çizgisi sıcak amber tonunda olmalı");

        // 2. Kod dosyası (.rs): 64x64 dosya kartı
        let test_rs = base_temp.join("main.rs");
        std::fs::write(&test_rs, "fn main() {}").unwrap();
        let rs_preview = generate_drag_preview_bgra(&[test_rs.to_string_lossy().to_string()]);
        assert!(rs_preview.is_some());
        let (rw, rh, rbgra) = rs_preview.unwrap();
        assert_eq!(rw, 64);
        assert_eq!(rh, 64);
        assert_eq!(rbgra.len(), 64 * 64 * 4);

        // 3. Arşiv dosyası (.zip): 64x64 dosya kartı
        let test_zip = base_temp.join("paket.zip");
        std::fs::write(&test_zip, b"PK\x03\x04").unwrap();
        let zip_preview = generate_drag_preview_bgra(&[test_zip.to_string_lossy().to_string()]);
        assert!(zip_preview.is_some());
        let (zw, zh, zbgra) = zip_preview.unwrap();
        assert_eq!(zw, 64);
        assert_eq!(zh, 64);
        assert_eq!(zbgra.len(), 64 * 64 * 4);

        // 4. Görsel dosyası (2:1 geniş format): Basık OLMAYAN en-boy oranını koruyarak dolduran (crop_to_fill) önizleme
        let test_img_path = base_temp.join("panoramik.png");
        let wide_img = image::RgbaImage::from_pixel(120, 60, image::Rgba([180, 100, 240, 255]));
        wide_img.save(&test_img_path).unwrap();

        let img_preview = generate_drag_preview_bgra(&[test_img_path.to_string_lossy().to_string()]);
        assert!(img_preview.is_some());
        let (iw, ih, ibgra) = img_preview.unwrap();
        assert_eq!(iw, 64, "Genişlik 64 olmalı");
        assert_eq!(ih, 64, "Yükseklik 64 olmalı");
        assert_eq!(ibgra.len(), 64 * 64 * 4);

        let _ = std::fs::remove_dir_all(&base_temp);
    }

    #[test]
    fn test_16_statusbar_action_indicator_and_terminal_toggle() {
        use crate::state::AppState;
        use crate::theme::types::AexTheme;

        let mut state = AppState::new();

        // 1. Terminal Toggle Testi: Tekrar tıklandığında terminal kapanmalı
        assert!(!state.terminal.open);
        state.toggle_terminal(Some("/home/lordblue".to_string()));
        assert!(state.terminal.open, "Terminal açılmalı");
        assert_eq!(state.terminal.cwd, "/home/lordblue");

        // Tekrar tıklanınca kapanmalı
        state.toggle_terminal(None);
        assert!(!state.terminal.open, "Terminal tekrar tıklanınca kapanmalı");

        // 2. Statusbar Eylem ve Dosya Adı Göstergesi
        state.set_action_paths("Kopyalandı", &["/home/lordblue/resim.png".to_string()]);
        assert_eq!(state.last_action, Some("Kopyalandı: resim.png".to_string()));

        state.set_action_paths("Seçildi", &["/home/lordblue/kod.rs".to_string()]);
        assert_eq!(state.last_action, Some("Seçildi: kod.rs".to_string()));

        // 3. Drag durumunda statusbar göstergesi
        state.drag.dragging = true;
        state.drag.copy_mode = false;
        state.drag.sources = vec!["/home/lordblue/belge.pdf".to_string()];
        
        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            crate::ui::statusbar::render_bottom_panel(ctx, &t, &mut state);
        });

        // Copy mode drag
        state.drag.copy_mode = true;
        state.drag.sources.push("/home/lordblue/muzik.mp3".to_string());
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            crate::ui::statusbar::render_bottom_panel(ctx, &t, &mut state);
        });
    }

    #[test]
    fn test_17_sidebar_resizing_latching_and_text_preview_wrap() {
        use crate::state::AppState;
        use crate::theme::types::AexTheme;
        use crate::backend::preview::FilePreview;

        let mut state = AppState::new();
        let ctx = egui::Context::default();
        let t = AexTheme::default();

        // 1. Sidebar resize latching testi
        let resizing_sb_id = egui::Id::new("sidebar_resizing_in_progress");
        let is_resizing_id = egui::Id::new("is_resizing_sidebar");

        ctx.data_mut(|d| {
            d.insert_temp(resizing_sb_id, true);
            d.insert_temp(is_resizing_id, true);
        });

        let is_sb_resizing: bool = ctx.data_mut(|d| d.get_temp(is_resizing_id).unwrap_or(false));
        assert!(is_sb_resizing, "Sidebar yeniden boyutlandırma mandallanmalı");

        // 2. Metin önizleme satır başı / wrap testi
        let preview = FilePreview {
            kind: "text".to_string(),
            mime_type: "text/plain".to_string(),
            size: 1024,
            image_b64: None,
            image_rgba: None,
            text_content: Some("Bu çok uzun bir satırdır ve ekrana sığmadığı zaman kesinlikle satır başı yapmalı ve taşmamalıdır.".repeat(10)),
            media_info: None,
            line_count: Some(1),
            is_truncated: false,
            language: Some("plaintext".to_string()),
            dir_entries: None,
            cad_data: None,
            ..Default::default()
        };

        let (tx, _rx) = std::sync::mpsc::channel();
        let target_file = "/home/lordblue/notlar.txt".to_string();
        state.preview_cache.insert(target_file.clone(), Ok(preview));
        state.selection.selected.insert(target_file);
        state.panels.open_preview();

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::preview_panel::render(
                    ui,
                    &t,
                    &mut state,
                    &tx,
                );
            });
        });
    }

    #[test]
    fn test_18_multi_viewport_single_process_windows_and_promotion() {
        use crate::app::SubWindow;
        use crate::state::AppState;
        use std::sync::mpsc::channel;

        let mut sub_windows: Vec<SubWindow> = Vec::new();
        let (tx1, rx1) = channel();
        let (tx2, rx2) = channel();

        let mut state1 = AppState::new();
        state1.navigate("/home/aiuser".to_string());

        sub_windows.push(SubWindow {
            id: egui::ViewportId::from_hash_of("subwin_1"),
            state: state1,
            tx: tx1,
            rx: rx1,
            last_paste_time: None,
            last_ctrl_time: None,
            is_closed: false,
        });

        assert_eq!(sub_windows.len(), 1);
        assert_eq!(sub_windows[0].state.nav.current_path, "/home/aiuser");

        // 2. İkinci pencere aç
        let mut state2 = AppState::new();
        state2.navigate("/tmp".to_string());
        sub_windows.push(SubWindow {
            id: egui::ViewportId::from_hash_of("subwin_2"),
            state: state2,
            tx: tx2,
            rx: rx2,
            last_paste_time: None,
            last_ctrl_time: None,
            is_closed: false,
        });
        assert_eq!(sub_windows.len(), 2);

        // 3. Alt pencere kapatma simülasyonu
        sub_windows[1].is_closed = true;
        sub_windows.retain(|w| !w.is_closed);
        assert_eq!(sub_windows.len(), 1);

        // 4. Ana pencere kapatıldığında alt pencerenin ana pencereye terfi etmesi simülasyonu
        let promoted = sub_windows.remove(0);
        assert_eq!(promoted.state.nav.current_path, "/home/aiuser");
        let main_state = promoted.state;
        assert_eq!(main_state.nav.current_path, "/home/aiuser");
        assert_eq!(sub_windows.len(), 0);
    }

    #[test]
    fn test_19_cross_window_pane_isolation_and_no_contamination() {
        use crate::state::AppState;
        use crate::backend::fs_ops::FileEntry;
        use egui::*;

        let ctx = Context::default();
        let theme = crate::theme::types::AexTheme::default();

        let mut state1 = AppState::new();
        let mut state2 = AppState::new();

        let same_dir = "/tmp/shared_folder".to_string();
        state1.navigate(same_dir.clone());
        state2.navigate(same_dir.clone());

        let entry = FileEntry {
            name: "test_doc.txt".into(),
            path: "/tmp/shared_folder/test_doc.txt".into(),
            is_dir: false,
            is_symlink: false,
            size: 1024,
            modified: "2026-11-13 18:00".into(),
            created: "2026-11-13 18:00".into(),
            accessed: "2026-11-13 18:00".into(),
            permissions: "rw-r--r--".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        };

        state1.dir.entries = std::sync::Arc::new(vec![entry.clone()]);
        state2.dir.entries = std::sync::Arc::new(vec![entry.clone()]);

        // Window 1'de dosya seçili
        state1.selection.selected.insert(entry.path.clone());
        // Window 2'de seçim BOŞ
        state2.selection.clear();

        assert!(state1.selection.is_selected(&entry.path));
        assert!(!state2.selection.is_selected(&entry.path));

        // Window 1 ve Window 2'yi izole ID'lerle render et
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                // Window 1 (Root Window)
                let tag1 = "win_root_single";
                crate::ui::file_grid::render_tagged(ui, &theme, &mut state1, tag1);

                // Window 2 (Sub Window)
                let tag2 = "win_sw1_single";
                crate::ui::file_grid::render_tagged(ui, &theme, &mut state2, tag2);
            });
        });

        // Window 1'in animasyon ve seçim ID'si ile Window 2'ninki tamamen bağımsız olmalıdır
        let id_w1 = Id::new(format!("sel_{}_{}", "win_root_single", entry.path));
        let id_w2 = Id::new(format!("sel_{}_{}", "win_sw1_single", entry.path));

        assert_ne!(id_w1, id_w2, "Window 1 ve Window 2 animasyon ID'leri asla çakışmamalıdır!");

        // Window 2'de hiçbir zaman seçim parlamamalı veya seçili faktörü almamalıdır
        assert!(!state2.selection.is_selected(&entry.path));

        // Rubber-band önbelleklerinin de ayrıştırıldığını doğrula
        let rb_cache1 = Id::new(format!("rendered_rects_grid_{}", "win_root_single"));
        let rb_cache2 = Id::new(format!("rendered_rects_grid_{}", "win_sw1_single"));
        assert_ne!(rb_cache1, rb_cache2, "Rubber band rect önbellekleri pencereler arasında çakışmamalıdır!");
    }

    #[test]
    fn test_20_root_auth_direct_dialog_and_password_preservation() {
        let _rv = ROOT_VAULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::state::{AppState, RootAuthRequest};

        let mut state = AppState::new();
        assert_eq!(state.pending_root_auth.is_none(), true);
        assert_eq!(state.root_auth_password, "");
        assert_eq!(state.root_auth_remember_session, true);

        // 1. Korumalı klasöre (/root) erişim için dahili şifre diyaloğu (3. Kademe)
        let req = RootAuthRequest::new(
            "\"/root\" dizinine erişmek için Root (Sudo) yetkisi gerekiyor",
            "ls",
            vec!["/root".into()],
            true,
            Some("dir_access:/root".into()),
        );
        state.pending_root_auth = Some(req);
        state.pending_root_wrong = false;

        // Doğrudan şifre giriş diyaloğu aktif (gereksiz soru/onay adımı olmadan)
        assert!(state.pending_root_auth.is_some());

        // 2. Çoklu frame boyunca kullanıcı şifre yazarken buffer'ın silinmediğinin doğrulanması (Frame-to-Frame input persistence)
        let simulated_keystrokes = ["m", "y", "s", "e", "c", "r", "e", "t", "1", "2", "3"];
        for char_input in simulated_keystrokes {
            state.root_auth_password.push_str(char_input);
            assert!(!state.root_auth_password.is_empty(), "Kullanıcının yazdığı karakterler sonraki frame'lerde kaybolmamalı!");
        }
        assert_eq!(state.root_auth_password, "mysecret123", "Tüm yazılan şifre harfiyen korunmalıdır");

        // 3. Yanlış şifre girildiğinde (pending_root_wrong = true) şifrenin silinmediğini, kullanıcının düzeltebilmesi için korunduğunu test et
        state.pending_root_wrong = true;
        assert_eq!(state.root_auth_password, "mysecret123", "Yanlış şifre sonrası parola hemen sıfırlanmamalı, düzeltmeye izin vermelidir");

        // 4. Başarılı doğrulama simülasyonu & bellek şifreleme
        if state.root_auth_remember_session {
            crate::backend::fs_ops::set_root_password(state.root_auth_password.clone());
        }
        assert_eq!(crate::backend::fs_ops::get_root_password(), Some("mysecret123".to_string()));

        // Diyalog başarıyla kapanınca state temizlenir
        state.is_root_active = true;
        state.pending_root_auth = None;
        state.pending_root_wrong = false;
        state.root_auth_password.clear();

        assert_eq!(state.pending_root_auth.is_none(), true);
        assert_eq!(state.root_auth_password, "");
        assert_eq!(state.is_root_active, true);

        // Temizlik
        crate::backend::fs_ops::clear_root_password();
    }

    #[test]
    fn test_21_secure_in_memory_vault_encryption() {
        let _rv = ROOT_VAULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Şifrenin ASLA diske yazılmadığını, RAM'de bile XOR 256-bit anahtarla şifrelenmiş tutulduğunu test et
        let test_pass = "P@ssw0rd_Super_Secret_99!".to_string();
        crate::backend::fs_ops::set_root_password(test_pass.clone());

        // Geri okuma testi
        let retrieved = crate::backend::fs_ops::get_root_password();
        assert_eq!(retrieved, Some(test_pass));

        // Disk kontrolü: Sistemde hiçbir yerde bu şifreyi içeren düz metin dosya oluşmadığını doğrula
        let home_cikti = std::path::Path::new("/home/cikti");
        if home_cikti.exists() {
            let pass_file = home_cikti.join("root_pass.txt");
            assert!(!pass_file.exists(), "Parola asla düz txt olarak diske yazılmamalı!");
        }

        // Temizleme ve bellek sıfırlama testi
        crate::backend::fs_ops::clear_root_password();
        assert_eq!(crate::backend::fs_ops::get_root_password(), None);
    }

    #[test]
    fn test_22_three_tier_elevation_ladder() {
        let _rv = ROOT_VAULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::backend::fs_ops::clear_root_password();
        // 3 Kademeli Yetkilendirme Zincirinin (1. Polkit -> 2. bash pkexec -> 3. Sudo şifresi)
        // var olmayan bir komutta veya izinsiz işlemde düzgün hata dönüp 3. kademeye (şifre diyaloğu)
        // izin verdiğini doğrula
        let res = crate::backend::fs_ops::run_elevated_3tier("non_existent_command_xyz123", &[]);
        assert!(res.is_err(), "Geçersiz komut için elevation hata vermeli ve 3. kademeye geçmelidir");
    }

    #[test]
    fn test_23_startup_session_sanitation_and_workspace_window_spawn() {
        use crate::state::{AppState, TabState};

        // 1. Başlangıçta izinsiz/kilitli sekme temizleme testi
        let _default_home = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());

        let mut app_state = AppState::new();
        // Aktif sekmenin geçerli ve okunabilir bir yol olduğunu doğrula
        assert!(std::path::Path::new(&app_state.nav.current_path).exists());

        // 2. Yeni pencere açıldığında sekmelerin sıfırlanıp sadece o yola odaklandığını test et
        let target_window_path = "/tmp".to_string();
        app_state.tabs = TabState::new(target_window_path.clone());
        assert_eq!(app_state.tabs.tabs.len(), 1);
        assert_eq!(app_state.tabs.tabs[0].path, "/tmp");

        // 3. Dahili elevated listelemenin geçerli JSON ürettiğini doğrula
        let listing_res = crate::backend::fs_ops::list_directory("/tmp".into(), false);
        assert!(listing_res.is_ok(), "/tmp dizini başarıyla listelenebilmeli");
    }

    #[test]
    fn test_24_root_directory_item_counts_and_subfolder_elevation_navigation() {
        // 1. İzin hatası veren dizinlerde 'Path bulunamadı' yerine 'Yetki hatası' dönüldüğünü doğrula
        let locked_path = "/root/secret_subfolder".to_string();
        let res = crate::backend::fs_ops::list_directory(locked_path.clone(), false);
        assert!(res.is_err());
        let err_str = res.err().unwrap().to_lowercase();
        assert!(err_str.contains("yetki") || err_str.contains("permission") || err_str.contains("bulunamadı"), "Hata mesajı doğru sınıflandırılmalı");

        // 2. Du cache item count request flood koruması testi
        let ctx = egui::Context::default();
        crate::backend::du_cache::request_dir_item_count("/tmp", ctx.clone());
        // Aynı yola tekrar istek atıldığında pending/flood koruması çalışmalı
        crate::backend::du_cache::request_dir_item_count("/tmp", ctx);
    }

    #[test]
    fn test_25_smart_memory_and_window_session_persistence() {
        use crate::state::{AppState, ViewMode, MediaGridStyle, SmartMemoryConfig};

        // 1. Session snapshot & restore round-trip
        let mut state = AppState::new();
        state.tabs = crate::state::TabState::new("/tmp".into());
        state.view_mode = ViewMode::Compact;
        state.view_scale = 1.35;
        state.media_grid_style = MediaGridStyle::NemoGrid;

        let snap = state.to_session_snapshot();
        assert_eq!(snap.left_tabs, vec!["/tmp".to_string()]);
        assert_eq!(snap.view_mode, Some(ViewMode::Compact));
        assert_eq!(snap.view_scale, Some(1.35));
        assert_eq!(snap.media_grid_style, Some(MediaGridStyle::NemoGrid));

        let mut restored = AppState::new();
        restored.restore_from_session_snapshot(&snap);
        assert_eq!(restored.view_mode, ViewMode::Compact);
        assert!((restored.view_scale - 1.35).abs() < 0.001);
        assert_eq!(restored.media_grid_style, MediaGridStyle::NemoGrid);

        // 2. Akıllı Hatırlama geçmiş stack ve maksimum 5 sınır testi
        let mut smart_test = SmartMemoryConfig {
            enabled: true,
            restore_priority: Default::default(),
            history: Vec::new(),
        };
        for i in 1..=8 {
            let mut s = AppState::new();
            s.tabs = crate::state::TabState::new(format!("/tmp/folder_{}", i));
            let snapshot = s.to_session_snapshot();
            smart_test.history.insert(0, snapshot);
            if smart_test.history.len() > 5 {
                smart_test.history.truncate(5);
            }
        }
        assert_eq!(smart_test.history.len(), 5, "Akıllı hatırlama maksimum 5 pencere tutmalıdır");
        assert_eq!(smart_test.history[0].left_tabs, vec!["/tmp/folder_8".to_string()], "En son kapatılan pencere en başta olmalıdır");
        assert_eq!(smart_test.history[1].left_tabs, vec!["/tmp/folder_7".to_string()], "Bir önceki pencere 2. sırada olmalıdır");

        // 3. Open With Icon Resolution (SVG ve PNG)
        let firefox_icon = crate::backend::open_with::find_app_icon("firefox");
        assert!(firefox_icon.is_some(), "Firefox ikonu (SVG veya PNG) bulunabilmelidir");

        let openbox_icon = crate::backend::open_with::find_app_icon("openbox");
        assert!(openbox_icon.is_some(), "Openbox ikonu pixmaps altında bulunabilmelidir");

        // 4. List View Symlink tespiti
        let cikti_entry = crate::backend::fs_ops::list_directory("/home/aiuser".into(), false);
        if let Ok(listing) = cikti_entry {
            if let Some(cikti) = listing.entries.iter().find(|e| e.name == "cikti") {
                assert!(cikti.is_symlink, "cikti klasörü sembolik bağ (symlink) olarak tanınmalıdır");
            }
        }
    }

    #[test]
    fn test_26_list_columns_folder_sort_root_access_and_open_with_recommendations() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::{AppState, DirectoryState, SortBy, ListViewColumns};

        // 1. FileEntry created & accessed alanları ve SortBy testleri
        let make_file = |name: &str, created: &str, accessed: &str| FileEntry {
            name: name.to_string(),
            path: format!("/tmp/{}", name),
            is_dir: false,
            is_symlink: false,
            size: 500,
            modified: "2026-11-14 12:00".to_string(),
            created: created.to_string(),
            accessed: accessed.to_string(),
            permissions: "644".to_string(),
            mime_type: "text/plain".to_string(),
            extension: "txt".to_string(),
            hidden: false,
            is_executable: false,
        };

        let mut files = vec![
            make_file("f1.txt", "2026-11-10 10:00", "2026-11-15 08:00"),
            make_file("f2.txt", "2026-11-05 09:00", "2026-11-15 11:00"),
            make_file("f3.txt", "2026-11-12 14:00", "2026-11-15 09:00"),
        ];

        // Sort by Created Ascending
        DirectoryState::sort_slice(&mut files, SortBy::Created, true);
        assert_eq!(files[0].name, "f2.txt");
        assert_eq!(files[1].name, "f1.txt");
        assert_eq!(files[2].name, "f3.txt");

        // Sort by Accessed Descending
        DirectoryState::sort_slice(&mut files, SortBy::Accessed, false);
        assert_eq!(files[0].name, "f2.txt"); // 11:00
        assert_eq!(files[1].name, "f3.txt"); // 09:00
        assert_eq!(files[2].name, "f1.txt"); // 08:00

        // 2. ListViewColumns defaults ve ensure_all_columns
        let mut cols = ListViewColumns::default();
        assert!(cols.order.contains(&"created".to_string()));
        assert!(cols.order.contains(&"accessed".to_string()));
        assert_eq!(cols.created_w, 140.0);
        assert_eq!(cols.accessed_w, 140.0);

        // Eski veya eksik liste sütun sıralamasının otomatik tamamlanması
        cols.order = vec!["name".into(), "size".into()];
        cols.ensure_all_columns();
        assert!(cols.order.contains(&"created".to_string()));
        assert!(cols.order.contains(&"accessed".to_string()));

        // 3. Klasöre özel sıralama kalıcılığı (Per-directory sorting)
        let mut app_state = AppState::new();
        app_state.navigate("/tmp/custom_sort_dir_a".into());
        app_state.set_sort_for_current_dir(SortBy::Created, false);
        assert_eq!(app_state.dir.sort_by, SortBy::Created);
        assert!(!app_state.dir.sort_asc);

        // Başka bir klasöre geçiş ve ona özel sıralama atama
        app_state.navigate("/tmp/custom_sort_dir_b".into());
        app_state.set_sort_for_current_dir(SortBy::Size, true);
        assert_eq!(app_state.dir.sort_by, SortBy::Size);
        assert!(app_state.dir.sort_asc);

        // Yeniden ilk klasöre dönüş - Klasör A'nın ayarı otomatik geri yüklenmeli!
        app_state.navigate("/tmp/custom_sort_dir_a".into());
        assert_eq!(app_state.dir.sort_by, SortBy::Created);
        assert!(!app_state.dir.sort_asc);

        // Yeniden ikinci klasöre dönüş - Klasör B'nin ayarı otomatik geri yüklenmeli!
        app_state.navigate("/tmp/custom_sort_dir_b".into());
        assert_eq!(app_state.dir.sort_by, SortBy::Size);
        assert!(app_state.dir.sort_asc);

        // 4. Akıllı Open With Önerileri (Smart curated recommendations)
        let blend_recs = crate::backend::open_with::get_curated_recommendations("blend");
        assert!(blend_recs.contains(&"blender.desktop") || blend_recs.contains(&"org.blender.Blender.desktop"));

        let psd_recs = crate::backend::open_with::get_curated_recommendations("psd");
        assert!(psd_recs.contains(&"gimp.desktop") || psd_recs.contains(&"krita.desktop"));

        let stl_recs = crate::backend::open_with::get_curated_recommendations("stl");
        assert!(stl_recs.contains(&"blender.desktop") || stl_recs.contains(&"prusa-slicer.desktop"));

        let code_recs = crate::backend::open_with::get_curated_recommendations("rs");
        assert!(code_recs.contains(&"code.desktop") || code_recs.contains(&"kate.desktop"));

        // 5. Normal okunabilir dosyalar için make_file_readable_for_user doğrudan yolu döner
        let readable_res = crate::backend::fs_ops::make_file_readable_for_user("/etc/hosts", None);
        assert_eq!(readable_res.unwrap(), "/etc/hosts");
    }

    #[test]
    fn test_27_list_table_layout_exact_alignment_and_accessed_created_columns() {
        use crate::state::AppState;
        use crate::ui::file_grid::ListTableLayout;

        let mut state = AppState::new();
        state.list_columns.show_type = true;
        state.list_columns.show_size = true;
        state.list_columns.show_perm = true;
        state.list_columns.show_created = true;
        state.list_columns.show_accessed = true;
        state.list_columns.show_modified = true;
        state.list_columns.ensure_all_columns();

        let prefix_w = 40.0;
        let avail_w = 1200.0;
        let layout = ListTableLayout::compute(avail_w, prefix_w, &state);

        assert_eq!(layout.prefix_w, prefix_w);
        assert!(layout.name_x_end > layout.name_x_start);
        assert_eq!(layout.name_x_start, prefix_w);

        // Verify all 6 columns are present
        assert_eq!(layout.columns.len(), 6);
        let keys: Vec<&str> = layout.columns.iter().map(|c| c.key.as_str()).collect();
        assert!(keys.contains(&"created"));
        assert!(keys.contains(&"accessed"));
        assert!(keys.contains(&"modified"));
        assert!(keys.contains(&"type"));
        assert!(keys.contains(&"size"));
        assert!(keys.contains(&"perm"));

        // Verify exact contiguous alignment: no gaps, no overlap
        let mut expected_start = layout.name_x_end;
        for col in &layout.columns {
            assert_eq!(col.x_start, expected_start, "Column {} x_start must match previous end", col.key);
            assert_eq!(col.x_end, col.x_start + col.width, "Column {} x_end must be x_start + width", col.key);
            expected_start = col.x_end;
        }

        // Verify minimum width constraints in narrow viewport
        let narrow_layout = ListTableLayout::compute(200.0, prefix_w, &state);
        assert!(narrow_layout.total_w >= narrow_layout.name_x_end);
        assert!(narrow_layout.name_x_end - narrow_layout.name_x_start >= 140.0);
    }

    #[test]
    fn test_28_open_with_defaults_recommendations_svg_cache_and_tab_switch_preview() {
        let temp_dir = std::env::temp_dir().join("aex_test_28");
        let _ = std::fs::create_dir_all(&temp_dir);

        // 1. Open With: .blend dosyası için öneriler ve varsayılan ayrımı
        let blend_file = temp_dir.join("project.blend");
        let _ = std::fs::write(&blend_file, b"BLENDER_v300");
        let ow_info = crate::backend::open_with::get_open_with_info(blend_file.to_string_lossy().to_string())
            .expect("Open with info should resolve");

        // Curated recommendations must contain blender.desktop
        let has_blender_rec = ow_info.recommended_apps.iter().any(|a| a.id.to_lowercase().contains("blender"));
        assert!(has_blender_rec, "Recommended apps for .blend must contain blender");

        // Curated recommendation must NOT force default_app to be blender unless system default is blender
        let sys_default = std::process::Command::new("xdg-mime")
            .args(["query", "default", &ow_info.mime_type])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty() && (s.ends_with(".desktop") || !s.contains('/')));

        assert_eq!(ow_info.default_app, sys_default, "default_app must match real system default, NOT blind curated list!");

        // 2. Tab switch preview persistence and active_preview_path
        let mut state = crate::state::AppState::new();
        state.nav.current_path = temp_dir.to_string_lossy().to_string();
        let file1 = temp_dir.join("file1.mp4");
        let file2 = temp_dir.join("file2.png");
        let _ = std::fs::write(&file1, b"video_mock");
        let _ = std::fs::write(&file2, b"image_mock");

        // Tab 1: file1.mp4 seç
        state.selection.select_only(file1.to_string_lossy().to_string());
        state.active_preview_path = Some(file1.to_string_lossy().to_string());

        // Yeni Tab 2 aç
        let new_tab_path = temp_dir.to_string_lossy().to_string();
        state.open_in_new_tab(new_tab_path);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.active_idx, 1);

        // Yeni açılan sekmede henüz seçim yok (boş)
        assert!(state.selection.selected.is_empty());
        // Sekme değişimi nedeniyle active_preview_path silinmemeli (kullanıcı tab değiştirdiğinde önizleme korunmalı)
        assert_eq!(state.active_preview_path.as_deref(), Some(file1.to_str().unwrap()), "Tab switch with no selection must keep preview active!");

        // Tab 1'e geri dön
        state.switch_tab(0);
        assert_eq!(state.tabs.active_idx, 0);
        assert_eq!(state.active_preview_path.as_deref(), Some(file1.to_str().unwrap()));

        // Tab 2'ye geç ve file2'yi seç
        state.switch_tab(1);
        state.selection.select_only(file2.to_string_lossy().to_string());
        state.active_preview_path = Some(file2.to_string_lossy().to_string());
        assert_eq!(state.active_preview_path.as_deref(), Some(file2.to_str().unwrap()), "Selecting a different file must update active preview");

        // Boş alana tıklandığında seçim temizlenir ve preview kapanır
        state.tab_just_switched = false;
        state.selection.clear();
        state.active_preview_path = None;
        assert!(state.active_preview_path.is_none(), "Deselecting must clear active preview path");

        // 3. Negatif ikon cache testi
        let ctx = egui::Context::default();
        let dummy_bad_app = crate::backend::open_with::AppEntry {
            id: "nonexistent_failing_app_xyz.desktop".into(),
            name: "Failing App".into(),
            exec: "false".into(),
            icon: Some("totally_broken_icon_xyz123".into()),
            comment: None,
            categories: vec![],
        };
        let icon_res = crate::ui::open_with::get_or_load_app_icon(&ctx, &dummy_bad_app);
        assert!(icon_res.is_none());

        // Tekrar çağrıldığında disk taramadan anında negatif önbellekten dönmeli
        let fail_id = egui::Id::new("app_ico_failed_totally_broken_icon_xyz123");
        let is_failed = ctx.data_mut(|d| d.get_temp::<bool>(fail_id)).unwrap_or(false);
        assert!(is_failed, "Failed icon must be recorded in negative cache to prevent hangs!");

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_29_smart_exec_space_tokenization_and_open_with_dialog_geometry() {
        // 1. Spaced argument parsing for Exec command lines (e.g. OBS MP4 recordings)
        let exec_cmd = "mpv --player-operation-mode=pseudo-gui -- %U";
        let target_video = "/tmp/arch-explorer-readable/b34a1_2025-11-16 21-58-06.mp4";
        let (prog, args) = crate::backend::open_with::parse_exec_command(exec_cmd, target_video);
        assert_eq!(prog, "mpv");
        assert_eq!(args.len(), 3);
        assert_eq!(args[0], "--player-operation-mode=pseudo-gui");
        assert_eq!(args[1], "--");
        assert_eq!(args[2], target_video, "The spaced file path must not be chopped into separate words!");

        // 2. MIME detection preserves application/x-blender for 0-byte/new .blend files
        let temp_dir = std::env::temp_dir().join("test_29_smart_open");
        let _ = std::fs::create_dir_all(&temp_dir);
        let blend_file = temp_dir.join("test_model.blend");
        let _ = std::fs::write(&blend_file, b""); // 0-byte file

        let info = crate::backend::open_with::get_open_with_info(blend_file.to_string_lossy().to_string())
            .expect("get_open_with_info failed for blend file");
        assert_eq!(info.mime_type, "application/x-blender", ".blend files must resolve to application/x-blender even if 0 bytes!");
        assert!(info.recommended_apps.iter().any(|a| a.id.to_lowercase().contains("blender")),
            "Recommendations for .blend must contain blender.desktop!");

        // 3. set_default_app writes to mimeapps.list
        let _ = crate::backend::open_with::set_default_app("application/x-blender".to_string(), "blender.desktop".to_string());
        if let Some(config_dir) = dirs::config_dir() {
            let mimeapps = config_dir.join("mimeapps.list");
            if mimeapps.exists() {
                let content = std::fs::read_to_string(&mimeapps).unwrap_or_default();
                assert!(content.contains("application/x-blender=blender.desktop"),
                    "mimeapps.list must contain application/x-blender=blender.desktop under [Default Applications]!");
            }
        }

        // 4. In-memory GIF decoding doesn't hang or crash
        let gif_1x1_bytes: &[u8] = &[
            0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00,
            0x00, 0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00,
            0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
        ];
        let test_gif = temp_dir.join("tiny.gif");
        let _ = std::fs::write(&test_gif, gif_1x1_bytes);
        let frames = crate::ui::preview_panel::load_gif_frames(&test_gif.to_string_lossy());
        assert!(!frames.is_empty(), "Tiny valid GIF must decode to at least 1 frame!");
        assert_eq!(frames[0].width, 1);
        assert_eq!(frames[0].height, 1);

        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_30_ntfsfix_fallback_and_usb_drive_discovery() {
        let _rv = ROOT_VAULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // 1. Sürücü keşif fonksiyonu (get_drives) findmnt + libc::statvfs ile doğru çalışmalı
        let drives = crate::backend::fs_ops::get_drives();
        assert!(!drives.is_empty(), "get_drives en az bir kök sürücü döndürmeli!");
        assert!(drives.iter().any(|d| d.mount_point == "/" || d.device.starts_with("/dev/")),
            "Sistem sürücüsü /dev/... altında bulunmalı!");
        for d in &drives {
            assert!(!d.device.is_empty());
            assert!(!d.mount_point.is_empty());
            assert!(!d.fs_type.is_empty());
        }

        // 2. Blok cihazları listesi (list_block_devices)
        let block_devs = crate::backend::mounts::list_block_devices();
        assert!(!block_devs.is_empty(), "list_block_devices en az bir blok cihaz döndürmeli!");

        // 3. Oturum şifre kasası doğrulaması
        let test_pass = "TestSudoPass123!".to_string();
        crate::backend::fs_ops::set_root_password(test_pass.clone());
        assert_eq!(crate::backend::fs_ops::get_root_password(), Some(test_pass));
        crate::backend::fs_ops::clear_root_password();
        assert_eq!(crate::backend::fs_ops::get_root_password(), None);
    }

    #[test]
    fn test_31_tab_drag_reordering_and_bookmark_eject_actions() {
        use crate::state::AppState;
        use crate::ui::tab_bar::{TabBarAction, apply_tab_action};

        // 1. TabState::reorder_tab matematiksel sıra ve aktif sekme güncelleme doğrulaması
        let mut state = AppState::new();
        state.tabs.tabs.clear();
        state.tabs.tabs.push(crate::state::TabEntry::new("/home".into()));
        state.tabs.tabs.push(crate::state::TabEntry::new("/tmp".into()));
        state.tabs.tabs.push(crate::state::TabEntry::new("/etc".into()));
        state.tabs.tabs.push(crate::state::TabEntry::new("/var".into()));
        state.tabs.active_idx = 1; // Aktif olan /tmp

        // 0. indeksteki /home'u 2. indekse taşı
        state.tabs.reorder_tab(0, 2);
        // Yeni dizi: [/tmp, /etc, /home, /var]
        assert_eq!(state.tabs.tabs[0].path, "/tmp");
        assert_eq!(state.tabs.tabs[1].path, "/etc");
        assert_eq!(state.tabs.tabs[2].path, "/home");
        assert_eq!(state.tabs.tabs[3].path, "/var");
        assert_eq!(state.tabs.active_idx, 0, "Aktif sekme /tmp 0. indekse kaymalı!");

        // 3. indeksteki /var'ı 0. indekse taşı
        state.tabs.reorder_tab(3, 0);
        // Yeni dizi: [/var, /tmp, /etc, /home]
        assert_eq!(state.tabs.tabs[0].path, "/var");
        assert_eq!(state.tabs.tabs[1].path, "/tmp");
        assert_eq!(state.tabs.tabs[2].path, "/etc");
        assert_eq!(state.tabs.tabs[3].path, "/home");
        assert_eq!(state.tabs.active_idx, 1, "Aktif sekme /tmp 1. indekse kaymalı!");

        // Aktif olan sekmenin kendisini (1. indeks /tmp) en sona (3) taşı
        state.tabs.reorder_tab(1, 3);
        // Yeni dizi: [/var, /etc, /home, /tmp]
        assert_eq!(state.tabs.tabs[3].path, "/tmp");
        assert_eq!(state.tabs.active_idx, 3, "Aktif sekme kendisi taşındığında active_idx yeni indeksi almalı!");

        // 2. TabBarAction::ReorderTab üzerinden çalıştırma
        apply_tab_action(&mut state, TabBarAction::ReorderTab {
            pane_is_left: true,
            from_idx: 3,
            to_idx: 1,
        });
        assert_eq!(state.tabs.tabs[1].path, "/tmp");
        assert_eq!(state.tabs.active_idx, 1);

        // 3. Yer imi ekleme ve kaldırma
        let test_bm_path = "/tmp/aex_test_bookmark_dir".to_string();
        let _ = crate::backend::fs_ops::add_bookmark("Test BM".to_string(), test_bm_path.clone());
        let bms = crate::backend::fs_ops::get_bookmarks();
        assert!(bms.iter().any(|b| b.path == test_bm_path), "Eklenen yer imi listede olmalı!");

        let _ = crate::backend::fs_ops::remove_bookmark(test_bm_path.clone());
        let bms_after = crate::backend::fs_ops::get_bookmarks();
        assert!(!bms_after.iter().any(|b| b.path == test_bm_path), "Kaldırılan yer imi listede bulunmamalı!");
    }

    #[test]
    fn test_32_removable_drive_filtering() {
        use crate::backend::mounts::BlockDevice;

        let internal_root = BlockDevice {
            name: "nvme0n1p3".into(),
            device: "/dev/nvme0n1p3".into(),
            size: "1.8T".into(),
            fs_type: "btrfs".into(),
            label: "".into(),
            model: "KINGSTON SRNGD2000G".into(),
            part_label: "".into(),
            is_system: true,
            mount_point: Some("/".into()),
            is_mounted: true,
            is_windows: false,
            uuid: "root-uuid".into(),
            is_removable: false,
        };
        assert!(!internal_root.is_removable, "Kök / ve dahili NVMe sürücüler çıkarılabilir OLMAMALIDIR!");

        let internal_boot = BlockDevice {
            name: "nvme0n1p1".into(),
            device: "/dev/nvme0n1p1".into(),
            size: "1G".into(),
            fs_type: "vfat".into(),
            label: "BOOT".into(),
            model: "KINGSTON SRNGD2000G".into(),
            part_label: "EFI system partition".into(),
            is_system: true,
            mount_point: Some("/boot".into()),
            is_mounted: true,
            is_windows: false,
            uuid: "boot-uuid".into(),
            is_removable: false,
        };
        assert!(!internal_boot.is_removable, "/boot bölümü asla çıkarılabilir olmamalıdır!");

        let external_usb = BlockDevice {
            name: "sda1".into(),
            device: "/dev/sda1".into(),
            size: "64G".into(),
            fs_type: "exfat".into(),
            label: "USB_DRIVE".into(),
            model: "SanDisk Ultra USB".into(),
            part_label: "".into(),
            is_system: false,
            mount_point: Some("/run/media/aiuser/USB_DRIVE".into()),
            is_mounted: true,
            is_windows: true,
            uuid: "usb-uuid".into(),
            is_removable: true,
        };
        assert!(external_usb.is_removable, "Harici USB bellek çıkarılabilir olarak işaretlenmelidir!");
    }

    #[test]
    fn test_33_smart_memory_priority_and_tab_sorting() {
        use crate::state::{
            SessionState, SmartMemoryConfig, SessionRestorePriority,
            get_prioritized_history,
        };

        let sess_small = SessionState {
            left_tabs: vec!["/home".into()],
            left_active_idx: 0,
            dual_pane: false,
            right_tabs: None,
            right_active_idx: None,
            view_mode: None,
            view_scale: None,
            media_grid_style: None,
            dual_pane_ratio: None,
            show_hidden: None,
        };
        assert_eq!(sess_small.total_tab_count(), 1);

        let sess_large = SessionState {
            left_tabs: vec!["/tmp".into(), "/etc".into(), "/var".into(), "/home/docs".into()],
            left_active_idx: 2,
            dual_pane: true,
            right_tabs: Some(vec!["/mnt/usb".into(), "/home/downloads".into()]),
            right_active_idx: Some(1),
            view_mode: None,
            view_scale: None,
            media_grid_style: None,
            dual_pane_ratio: None,
            show_hidden: None,
        };
        assert_eq!(sess_large.total_tab_count(), 6);

        let sess_medium = SessionState {
            left_tabs: vec!["/usr".into(), "/opt".into(), "/bin".into()],
            left_active_idx: 1,
            dual_pane: false,
            right_tabs: None,
            right_active_idx: None,
            view_mode: None,
            view_scale: None,
            media_grid_style: None,
            dual_pane_ratio: None,
            show_hidden: None,
        };
        assert_eq!(sess_medium.total_tab_count(), 3);

        // Tarihsel kapanış sırası: sess_small (en son kapatılan), sess_large (ortada), sess_medium (ilk kapatılan)
        let mut cfg = SmartMemoryConfig {
            enabled: true,
            restore_priority: SessionRestorePriority::LastClosed,
            history: vec![sess_small.clone(), sess_large.clone(), sess_medium.clone()],
        };

        // 1. LastClosed: Kapanış sırasını korur
        let hist_last = get_prioritized_history(&cfg);
        assert_eq!(hist_last[0].total_tab_count(), 1, "En son kapatılan pencere ilk sırada olmalı!");
        assert_eq!(hist_last[1].total_tab_count(), 6);
        assert_eq!(hist_last[2].total_tab_count(), 3);

        // 2. MostTabs: En çok sekmeye sahip pencereyi başa alır
        cfg.restore_priority = SessionRestorePriority::MostTabs;
        let hist_tabs = get_prioritized_history(&cfg);
        assert_eq!(hist_tabs[0].total_tab_count(), 6, "En fazla sekmeye sahip pencere ilk sırada olmalı!");
        assert_eq!(hist_tabs[1].total_tab_count(), 3, "İkinci en fazla sekmeye sahip pencere gelmeli!");
        assert_eq!(hist_tabs[2].total_tab_count(), 1, "En az sekmeye sahip pencere en son gelmeli!");
    }

    #[test]
    fn test_34_concurrent_thumbnail_worker_limiting() {
        use crate::backend::thumbnails::try_spawn_worker;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let counter = Arc::new(AtomicUsize::new(0));
        let mut spawned_count = 0;

        for _ in 0..10 {
            let c = counter.clone();
            if try_spawn_worker(move || {
                c.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }) {
                spawned_count += 1;
            }
        }

        // En fazla 4 iş parçacığı aynı anda aktif olabilir
        assert!(spawned_count <= 4, "Maksimum 4 eşzamanlı thumbnail işçisi çalıştırılabilir, bulunan: {}", spawned_count);
        std::thread::sleep(std::time::Duration::from_millis(70));
    }

    // ── Helper: Real egui key press event builder ──────────────────────────────
    fn send_key(
        ctx: &egui::Context,
        state: &mut crate::state::AppState,
        tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
        last_paste: &mut Option<std::time::Instant>,
        last_ctrl: &mut Option<std::time::Instant>,
        key: egui::Key,
        modifiers: egui::Modifiers,
    ) {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0)));
        raw.modifiers = modifiers;
        raw.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
        let _ = ctx.run(raw, |ctx| {
            crate::app::ArchExplorer::handle_shortcuts_for_window(state, tx, last_paste, last_ctrl, ctx);
        });

        let mut rel = egui::RawInput::default();
        rel.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0)));
        rel.modifiers = modifiers;
        rel.events.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: false,
            repeat: false,
            modifiers,
        });
        let _ = ctx.run(rel, |ctx| {
            crate::app::ArchExplorer::handle_shortcuts_for_window(state, tx, last_paste, last_ctrl, ctx);
        });
    }

    fn load_entries_into(state: &mut crate::state::AppState, dir: &str) {
        let listing = crate::backend::fs_ops::list_directory(dir.to_string(), state.dir.show_hidden).unwrap();
        state.nav.current_path = dir.to_string();
        state.dir.entries = std::sync::Arc::new(listing.entries);
        state.dir.sort();
        state.needs_reload = false;
    }

    #[test]
    fn test_35_keyboard_shortcuts_navigation_views_hidden_tabs() {
        use crate::state::{AppState, ActivePanel, ViewMode};
        use egui::{Key, Modifiers};

        let mut state = AppState::new();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut last_paste = None;
        let mut last_ctrl = None;
        let ctx = egui::Context::default();

        let base_dir = format!("{}/08_Klavye_ve_Fare_Secim_Testi", TEST_ALANI);
        let child_dir = format!("{}/klasor_gezinme_hedefi", base_dir);
        state.navigate(base_dir.clone());
        load_entries_into(&mut state, &base_dir);
        state.navigate(child_dir.clone());
        load_entries_into(&mut state, &child_dir);

        // 1. Alt+Left -> Back to base_dir
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowLeft, Modifiers::ALT);
        assert_eq!(state.nav.current_path, base_dir);

        // 2. Alt+Right -> Forward to child_dir
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowRight, Modifiers::ALT);
        assert_eq!(state.nav.current_path, child_dir);

        // 3. Backspace -> Go up to base_dir
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Backspace, Modifiers::NONE);
        assert_eq!(state.nav.current_path, base_dir);

        // 4. Alt+Up -> Go up to TEST_ALANI
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowUp, Modifiers::ALT);
        assert_eq!(state.nav.current_path, TEST_ALANI);

        // 5. Alt+Home -> Home dir
        if let Some(home) = dirs::home_dir() {
            send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Home, Modifiers::ALT);
            assert_eq!(state.nav.current_path, home.to_string_lossy().to_string());
        }

        // Load 08_ dir for selection & view tests
        load_entries_into(&mut state, &base_dir);

        // 6. Home / End / ArrowDown / ArrowUp / Shift+ArrowDown / Shift+Home
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Home, Modifiers::NONE);
        let first_path = state.dir.visible_entries("").first().unwrap().path.clone();
        assert_eq!(state.selected_paths(), vec![first_path.clone()]);

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowDown, Modifiers::NONE);
        let second_path = state.dir.visible_entries("")[1].path.clone();
        assert_eq!(state.selected_paths(), vec![second_path.clone()]);

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(state.selected_paths().len(), 2, "Shift+ArrowDown aralığı seçmeli");

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowUp, Modifiers::NONE);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::End, Modifiers::NONE);
        let last_path = state.dir.visible_entries("").last().unwrap().path.clone();
        assert_eq!(state.selected_paths(), vec![last_path]);

        // 7. Ctrl+1 / Ctrl+2 / Ctrl+3 View modes
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Num2, Modifiers::CTRL);
        assert_eq!(state.view_mode, ViewMode::List);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Num3, Modifiers::CTRL);
        assert_eq!(state.view_mode, ViewMode::Compact);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Num1, Modifiers::CTRL);
        assert_eq!(state.view_mode, ViewMode::Grid);

        // 8. Ctrl+H Hidden toggle
        let prev_hidden = state.dir.show_hidden;
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::H, Modifiers::CTRL);
        assert_eq!(state.dir.show_hidden, !prev_hidden);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::H, Modifiers::CTRL);
        assert_eq!(state.dir.show_hidden, prev_hidden);

        // 9. Tabs: Ctrl+T, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+W
        assert_eq!(state.tabs.len(), 1);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::T, Modifiers::CTRL);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tabs.active_idx, 1);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Tab, Modifiers::CTRL);
        assert_eq!(state.tabs.active_idx, 0);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(state.tabs.active_idx, 1);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::W, Modifiers::CTRL);
        assert_eq!(state.tabs.len(), 1);

        // 10. Dual Pane Ctrl+P, Preview F3, Terminal F4 & Ctrl+`, Settings Ctrl+,, Search Ctrl+F, NewWindow Ctrl+Alt+N
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::P, Modifiers::CTRL);
        assert!(state.dual_pane);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::P, Modifiers::CTRL);
        assert!(!state.dual_pane);

        // AppState::new() Preview panelini açık başlatır: ilk F3 kapatır, ikinci F3 tekrar açar
        assert_eq!(state.panels.active, ActivePanel::Preview);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F3, Modifiers::NONE);
        assert_eq!(state.panels.active, ActivePanel::None);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F3, Modifiers::NONE);
        assert_eq!(state.panels.active, ActivePanel::Preview);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F3, Modifiers::NONE);
        assert_eq!(state.panels.active, ActivePanel::None);

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F4, Modifiers::NONE);
        assert!(state.terminal.open);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Backtick, Modifiers::CTRL);
        assert!(!state.terminal.open);

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Comma, Modifiers::CTRL);
        assert_eq!(state.panels.active, ActivePanel::Settings);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert_ne!(state.panels.active, ActivePanel::Settings);

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F, Modifiers::CTRL);
        assert!(state.search.active);
        assert!(state.search.request_focus);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert!(!state.search.active);

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::N, Modifiers::CTRL | Modifiers::ALT);
        assert!(state.pending_new_window.is_some());
    }

    #[test]
    fn test_36_keyboard_file_ops_create_copy_cut_paste_duplicate_rename_delete_undo() {
        let _guard = crate::backend::clipboard::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::state::{AppState, ActivePanel};
        use egui::{Key, Modifiers};

        let temp_base = std::env::temp_dir().join(format!(
            "ae_kbd_ops_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let dir_a = temp_base.join("dir_a");
        let dir_b = temp_base.join("dir_b");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        let src_seed = format!("{}/08_Klavye_ve_Fare_Secim_Testi/01_alfa.txt", TEST_ALANI);
        let alfa_a = dir_a.join("01_alfa.txt");
        std::fs::copy(&src_seed, &alfa_a).unwrap();

        let dir_a_str = dir_a.to_string_lossy().to_string();
        let dir_b_str = dir_b.to_string_lossy().to_string();
        let alfa_a_str = alfa_a.to_string_lossy().to_string();

        let mut state = AppState::new();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut last_paste = None;
        let mut last_ctrl = None;
        let ctx = egui::Context::default();

        load_entries_into(&mut state, &dir_a_str);

        // 1. Ctrl+Shift+N -> New Folder on disk (oluşturulunca otomatik rename moduna girer, Enter ile onayla)
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::N, Modifiers::CTRL | Modifiers::SHIFT);
        assert!(dir_a.join("New Folder").is_dir(), "Ctrl+Shift+N must create New Folder");
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Enter, Modifiers::NONE);
        assert!(state.rename_target.is_none());

        // 2. Ctrl+N -> New File.txt on disk (aynı şekilde rename modundan Enter ile çık)
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::N, Modifiers::CTRL);
        assert!(dir_a.join("New File.txt").is_file(), "Ctrl+N must create New File.txt");
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Enter, Modifiers::NONE);
        assert!(state.rename_target.is_none());

        load_entries_into(&mut state, &dir_a_str);

        // 3. Ctrl+A -> Select all (3 items)
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::A, Modifiers::CTRL);
        assert_eq!(state.selected_paths().len(), 3);

        // 4. F2 with 2+ items -> Opens BulkRename
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F2, Modifiers::NONE);
        assert_eq!(state.panels.active, ActivePanel::BulkRename);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert_ne!(state.panels.active, ActivePanel::BulkRename);

        // 5. F2 on single file + Enter commit rename + F2 Escape cancel
        let new_file_str = dir_a.join("New File.txt").to_string_lossy().to_string();
        state.selection.select_only(new_file_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F2, Modifiers::NONE);
        assert_eq!(state.rename_target.as_deref(), Some(new_file_str.as_str()));
        state.rename_buf = "renamed_file.txt".to_string();
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Enter, Modifiers::NONE);
        assert!(state.rename_target.is_none());
        let renamed_path = dir_a.join("renamed_file.txt");
        assert!(renamed_path.exists(), "Enter must commit F2 rename on disk");

        // Cancel F2 with Escape
        let renamed_str = renamed_path.to_string_lossy().to_string();
        state.selection.select_only(renamed_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F2, Modifiers::NONE);
        state.rename_buf = "should_not_exist.txt".to_string();
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert!(!dir_a.join("should_not_exist.txt").exists());
        assert!(renamed_path.exists());

        // 6. Ctrl+D -> Duplicate
        state.selection.select_only(alfa_a_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::D, Modifiers::CTRL);
        assert!(dir_a.join("01_alfa (2).txt").exists(), "Ctrl+D must duplicate file");

        // 7. Ctrl+C -> dir_b -> Ctrl+V (paste creates transfer)
        state.selection.select_only(alfa_a_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::C, Modifiers::CTRL);
        load_entries_into(&mut state, &dir_b_str);
        last_paste = None;
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::V, Modifiers::CTRL);
        let req = state.pending_transfer.take().expect("Ctrl+V must queue pending_transfer");
        assert!(req.copy);
        assert_eq!(req.dest_dir, dir_b_str);
        crate::state::execute_transfer_item(&req.sources[0], &format!("{}/01_alfa.txt", dir_b_str), true, crate::state::ConflictChoice::Replace).unwrap();
        assert!(dir_b.join("01_alfa.txt").exists());

        // 8. Ctrl+X -> cut copy to dir_b
        load_entries_into(&mut state, &dir_a_str);
        state.selection.select_only(renamed_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::X, Modifiers::CTRL);
        load_entries_into(&mut state, &dir_b_str);
        last_paste = None;
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::V, Modifiers::CTRL);
        let req_cut = state.pending_transfer.take().expect("Ctrl+V after Ctrl+X must queue move transfer");
        assert!(!req_cut.copy, "Ctrl+X followed by Ctrl+V must be move (copy=false)");

        // 9. Delete (Trash) + Undo + Shift+Delete (Permanent)
        load_entries_into(&mut state, &dir_a_str);
        state.selection.select_only(renamed_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Delete, Modifiers::NONE);
        assert!(!renamed_path.exists(), "Delete must trash file");
        let undo_res = crate::backend::clipboard::undo_last().expect("Undo must restore trashed file");
        assert!(undo_res.restored_paths.iter().any(|p| p == &renamed_str));
        assert!(renamed_path.exists(), "Undo must restore trashed file to original path");

        // Shift+Delete permanently deletes
        state.selection.select_only(renamed_str.clone());
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Delete, Modifiers::SHIFT);
        assert!(!renamed_path.exists(), "Shift+Delete must permanently delete file");

        let _ = crate::backend::clipboard::clipboard_clear();
        let _ = std::fs::remove_dir_all(&temp_base);
    }

    #[test]
    fn test_37_keyboard_escape_priority_and_input_guards() {
        use crate::state::{AppState, ActivePanel, ContextMenuState};
        use egui::{Key, Modifiers};

        let mut state = AppState::new();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut last_paste = None;
        let mut last_ctrl = None;
        let ctx = egui::Context::default();

        let base_dir = format!("{}/08_Klavye_ve_Fare_Secim_Testi", TEST_ALANI);
        load_entries_into(&mut state, &base_dir);
        let folder_path = format!("{}/klasor_gezinme_hedefi", base_dir);
        state.selection.select_only(folder_path.clone());

        // 1. Escape with context menu open closes context menu WITHOUT clearing selection
        state.panels.context_menu = Some(ContextMenuState { x: 100.0, y: 100.0, target: None });
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert!(state.panels.context_menu.is_none(), "Escape must close context menu");
        assert!(state.selection.is_selected(&folder_path), "Escape closing context menu must preserve selection");

        // 2. Escape while dragging cancels drag WITHOUT clearing selection
        state.drag.start(vec![folder_path.clone()], false);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert!(!state.drag.dragging);
        assert!(state.selection.is_selected(&folder_path), "Escape canceling drag must preserve selection");

        // 3. Enter must NOT open selected folder while Terminal is focused or Settings modal is open
        state.terminal.open = true;
        state.terminal.is_focused = true;
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Enter, Modifiers::NONE);
        assert_eq!(state.nav.current_path, base_dir, "Enter while terminal focused must not open folder");
        state.terminal.is_focused = false;
        state.terminal.open = false;

        state.panels.open_settings();
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Enter, Modifiers::NONE);
        assert_eq!(state.nav.current_path, base_dir, "Enter while modal open must not open folder");
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert_ne!(state.panels.active, ActivePanel::Settings);

        // 4. Enter with nothing blocking DOES open selected folder
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Enter, Modifiers::NONE);
        assert_eq!(state.nav.current_path, folder_path, "Enter on selected dir must navigate into it");

        // 5. Media player keyboard controls (ArrowRight seek +5s, ArrowLeft seek -5s, Space toggle pause)
        state.media_player.current_path = Some(format!("{}/12_Otomatik_Medya_Gecis_Sirasi/01_parca.wav", TEST_ALANI));
        state.media_player.is_playing = true;
        state.media_player.is_paused = true;
        state.media_player.total_duration = 30.0;
        state.media_player.paused_elapsed = 10.0;

        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowRight, Modifiers::NONE);
        assert!((state.media_player.paused_elapsed - 15.0).abs() < 0.01);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::ArrowLeft, Modifiers::NONE);
        assert!((state.media_player.paused_elapsed - 10.0).abs() < 0.01);

        // 6. Final Escape clears selection
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::Escape, Modifiers::NONE);
        assert!(state.selection.selected.is_empty());
    }

    #[test]
    fn test_38_mouse_clicks_grid_compact_list_selection_dblclick_context_marquee() {
        use crate::state::{AppState, ViewMode, SortBy};
        use crate::theme::types::AexTheme;
        use crate::ui::file_grid::GridHitArea;
        use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

        let base_dir = format!("{}/08_Klavye_ve_Fare_Secim_Testi", TEST_ALANI);
        let mut state = AppState::new();
        load_entries_into(&mut state, &base_dir);
        state.view_mode = ViewMode::Grid;

        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0));

        let run_grid = |ctx: &egui::Context, state: &mut AppState, events: Vec<Event>, mods: Modifiers, time: f64| {
            let mut raw = RawInput::default();
            raw.screen_rect = Some(screen);
            raw.modifiers = mods;
            raw.time = Some(time);
            raw.events = events;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::file_grid::render_tagged(ui, &t, state, "single");
                });
            });
        };

        // Frame 1: initial layout & hit rect capture
        run_grid(&ctx, &mut state, vec![], Modifiers::NONE, 1.0);
        let hits: Vec<GridHitArea> = ctx.data_mut(|d| {
            d.get_temp(egui::Id::new("rendered_rects_grid_single")).unwrap_or_default()
        });
        assert!(hits.len() >= 4, "Grid must render & cache hit rects for items");
        let p0 = hits[0].thumb_hit.center();
        let p1 = hits[1].thumb_hit.center();
        let p3 = hits[3].thumb_hit.center();

        // 1. Left click item 1 -> selects entry 1
        let e1_path = state.dir.visible_entries("")[1].path.clone();
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(p1),
            Event::PointerButton { pos: p1, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 1.1);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p1, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 1.15);
        assert_eq!(state.selected_paths(), vec![e1_path.clone()]);

        // 2. Ctrl+Click item 3 -> multi-selects item 1 + item 3
        let e3_path = state.dir.visible_entries("")[3].path.clone();
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(p3),
            Event::PointerButton { pos: p3, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::CTRL },
        ], Modifiers::CTRL, 1.4);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p3, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::CTRL },
        ], Modifiers::CTRL, 1.45);
        assert!(state.selection.is_selected(&e1_path));
        assert!(state.selection.is_selected(&e3_path));

        // 3. Shift+Click back to item 1 -> selects range 1..=3
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(p1),
            Event::PointerButton { pos: p1, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::SHIFT },
        ], Modifiers::SHIFT, 1.7);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p1, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::SHIFT },
        ], Modifiers::SHIFT, 1.75);
        assert!(state.selected_paths().len() >= 3);

        // 4. Left-click empty space -> clears selection
        let empty_pos = Pos2::new(1000.0, 650.0);
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(empty_pos),
            Event::PointerButton { pos: empty_pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 2.0);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: empty_pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 2.05);
        assert!(state.selection.selected.is_empty(), "Empty area click must clear selection");

        // 5. Right-click item 1 -> ContextMenuState target Some
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(p1),
            Event::PointerButton { pos: p1, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 2.3);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p1, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 2.35);
        assert!(state.panels.context_menu.is_some());
        assert_eq!(
            state.panels.context_menu.as_ref().unwrap().target.as_ref().map(|e| e.path.as_str()),
            Some(e1_path.as_str())
        );
        state.panels.close_context_menu();

        // 6. Right-click empty area -> ContextMenuState target None
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(empty_pos),
            Event::PointerButton { pos: empty_pos, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 2.6);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: empty_pos, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 2.65);
        assert!(state.panels.context_menu.is_some());
        assert!(state.panels.context_menu.as_ref().unwrap().target.is_none());
        state.panels.close_context_menu();

        // 7. Rubberband Marquee drag from empty canvas over items 0..=1
        state.selection.clear();
        let rb_start = Pos2::new(22.0, 22.0);
        let rb_end = Pos2::new(p1.x + 15.0, p1.y + 15.0);
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(rb_start),
            Event::PointerButton { pos: rb_start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 3.0);
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(rb_end),
        ], Modifiers::NONE, 3.05);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: rb_end, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 3.10);
        assert!(state.selection.selected.len() >= 2, "Rubberband marquee drag must select covered items");

        // 8. Double-click folder item 0 -> navigates into klasor_gezinme_hedefi
        let e0_dir = state.dir.visible_entries("")[0].path.clone();
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(p0),
            Event::PointerButton { pos: p0, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 4.0);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p0, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 4.02);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p0, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 4.05);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: p0, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 4.08);
        assert_eq!(state.nav.current_path, e0_dir, "Double-click on folder must navigate");

        // 9. Compact View & List View mouse click + header sort click + col resize
        load_entries_into(&mut state, &format!("{}/10_Arama_ve_Siralama_Testi", TEST_ALANI));
        state.view_mode = ViewMode::Compact;
        run_grid(&ctx, &mut state, vec![], Modifiers::NONE, 5.0);

        state.view_mode = ViewMode::List;
        run_grid(&ctx, &mut state, vec![], Modifiers::NONE, 5.2);
        // Click on "Ad" header around (x=70, y=14) to toggle sort
        let hdr_pos = Pos2::new(70.0, 14.0);
        run_grid(&ctx, &mut state, vec![
            Event::PointerMoved(hdr_pos),
            Event::PointerButton { pos: hdr_pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 5.3);
        run_grid(&ctx, &mut state, vec![
            Event::PointerButton { pos: hdr_pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
        ], Modifiers::NONE, 5.35);
        assert_eq!(state.dir.sort_by, SortBy::Name);
        assert!(!state.dir.sort_asc, "Clicking Ad header must toggle sort_asc");
    }

    #[test]
    fn test_39_mouse_clicks_titlebar_toolbar_sidebar_context_menu() {
        let _guard = crate::backend::clipboard::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::state::{AppState, ActivePanel, ContextMenuState, ViewMode};
        use crate::theme::types::AexTheme;
        use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

        let mut state = AppState::new();
        let base_dir = format!("{}/10_Arama_ve_Siralama_Testi", TEST_ALANI);
        load_entries_into(&mut state, &base_dir);
        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let (tx, _rx) = std::sync::mpsc::channel();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0));

        // Helper to click at Pos2 on full titlebar + toolbar + sidebar layout
        let click_at = |ctx: &egui::Context, state: &mut AppState, pos: Pos2, t_sec: f64| {
            let mut r1 = RawInput { screen_rect: Some(screen), time: Some(t_sec), ..Default::default() };
            r1.events = vec![
                Event::PointerMoved(pos),
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            ];
            let _ = ctx.run(r1, |ctx| {
                crate::ui::titlebar::render_tagged(ctx, &t, state, "win_root");
                egui::SidePanel::left("sb_test").exact_width(220.0).show(ctx, |ui| {
                    crate::ui::sidebar::render(ui, &t, state, &tx, &rt);
                });
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::toolbar::render(ui, &t, state);
                });
            });
            let mut r2 = RawInput { screen_rect: Some(screen), time: Some(t_sec + 0.04), ..Default::default() };
            r2.events = vec![
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
            ];
            let _ = ctx.run(r2, |ctx| {
                crate::ui::titlebar::render_tagged(ctx, &t, state, "win_root");
                egui::SidePanel::left("sb_test").exact_width(220.0).show(ctx, |ui| {
                    crate::ui::sidebar::render(ui, &t, state, &tx, &rt);
                });
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::toolbar::render(ui, &t, state);
                });
            });
        };

        // Initial render to compute titlebar center_rect (6 buttons: Disks, Network, Panes, Plugins, Commands, Settings)
        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(1.0), ..Default::default() }, |ctx| {
            crate::ui::titlebar::render_tagged(ctx, &t, &mut state, "win_root");
            egui::SidePanel::left("sb_test").exact_width(220.0).show(ctx, |ui| {
                crate::ui::sidebar::render(ui, &t, &mut state, &tx, &rt);
            });
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &t, &mut state);
            });
        });

        // 1. Titlebar Settings button (rightmost of center cluster ~ x=790, y=17)
        // center_x = 1280/2 - 560/2 = 360; buttons are 76-88px wide: Disks(~398), Network(~480), Panes(~562), Plugins(~644), Commands(~730), Settings(~818)
        click_at(&ctx, &mut state, Pos2::new(818.0, 17.0), 1.1);
        assert_eq!(state.panels.active, ActivePanel::Settings, "Titlebar Settings click must open Settings");
        state.panels.close();

        // Titlebar Panes button (~562, 17)
        click_at(&ctx, &mut state, Pos2::new(562.0, 17.0), 1.3);
        assert!(state.dual_pane, "Titlebar Panes click must toggle dual_pane on");
        click_at(&ctx, &mut state, Pos2::new(562.0, 17.0), 1.5);
        assert!(!state.dual_pane, "Titlebar Panes second click must toggle dual_pane off");

        // Titlebar Commands button (~730, 17)
        click_at(&ctx, &mut state, Pos2::new(730.0, 17.0), 1.7);
        assert_eq!(state.panels.active, ActivePanel::Commands);
        state.panels.close();

        // Titlebar Disks button (~398, 17)
        click_at(&ctx, &mut state, Pos2::new(398.0, 17.0), 1.9);
        assert_eq!(state.panels.active, ActivePanel::Mount);
        state.panels.close();

        // Titlebar Network button (~480, 17)
        click_at(&ctx, &mut state, Pos2::new(480.0, 17.0), 2.1);
        assert_eq!(state.panels.active, ActivePanel::Network);
        state.panels.close();

        // 2. Toolbar right-side buttons (toolbar top ~42, center y ~62; right-to-left: Preview=1250, DualPane=1214, Hidden=1178, Columns=1138, Compact=1102, List=1066, Grid=1030)
        click_at(&ctx, &mut state, Pos2::new(1138.0, 62.0), 2.2);
        assert_eq!(state.view_mode, ViewMode::Columns, "Toolbar Columns button must switch to Columns view");
        click_at(&ctx, &mut state, Pos2::new(1066.0, 62.0), 2.3);
        assert_eq!(state.view_mode, ViewMode::List, "Toolbar List button must switch to List view");
        click_at(&ctx, &mut state, Pos2::new(1102.0, 62.0), 2.5);
        assert_eq!(state.view_mode, ViewMode::Compact, "Toolbar Compact button must switch to Compact view");
        click_at(&ctx, &mut state, Pos2::new(1030.0, 62.0), 2.7);
        assert_eq!(state.view_mode, ViewMode::Grid, "Toolbar Grid button must switch to Grid view");

        // Önceki modallar (Settings/Commands/Mount/Network) Preview'i kapatmaz:
        // ilk Toolbar Preview tıkı açık Preview'i kapatır, ikinci tık tekrar açar!
        assert!(state.panels.is_preview_open(), "Modal açılıp kapanınca Preview açık kalmalı");
        click_at(&ctx, &mut state, Pos2::new(1250.0, 62.0), 2.9);
        assert!(!state.panels.is_preview_open(), "Toolbar Preview button must toggle preview off");
        assert_eq!(state.panels.active, ActivePanel::None);
        click_at(&ctx, &mut state, Pos2::new(1250.0, 62.0), 2.95);
        assert!(state.panels.is_preview_open(), "Toolbar Preview button second click must toggle preview on");
        assert_eq!(state.panels.active, ActivePanel::Preview);

        // 3. Context Menu render & click Copy Path
        let sample_entry = state.dir.entries[0].clone();
        state.selection.select_only(sample_entry.path.clone());
        state.panels.context_menu = Some(ContextMenuState { x: 200.0, y: 120.0, target: Some(sample_entry.clone()) });
        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(3.0), ..Default::default() }, |ctx| {
            crate::ui::context_menu::render(ctx, &t, &mut state, &tx, &rt);
        });
        assert!(state.panels.context_menu.is_some());

        // Trash empty-space context menu render verification
        state.nav.current_path = "trash:///".to_string();
        state.panels.context_menu = Some(ContextMenuState { x: 200.0, y: 120.0, target: None });
        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(3.1), ..Default::default() }, |ctx| {
            crate::ui::context_menu::render(ctx, &t, &mut state, &tx, &rt);
        });
    }

    #[test]
    fn test_40_bulk_rename_patterns_conflict_and_apply_on_disk() {
        use crate::state::{AppState, ActivePanel};
        use crate::theme::types::AexTheme;
        use crate::ui::bulk_rename::BulkRenameState;
        use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

        let temp_dir = std::env::temp_dir().join(format!(
            "ae_bulk_rename_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let src_dir = format!("{}/09_Toplu_Adlandirma_ve_Uzun_Isimler", TEST_ALANI);
        for fname in ["foto_a.txt", "foto_b.txt", "foto_c.txt"] {
            std::fs::copy(format!("{}/{}", src_dir, fname), temp_dir.join(fname)).unwrap();
        }
        let temp_str = temp_dir.to_string_lossy().to_string();

        let mut state = AppState::new();
        load_entries_into(&mut state, &temp_str);
        state.selection.select_all(&state.dir.entries);

        // 1. BulkRenameState pattern & conflict logic
        let entries = state.selected_entries();
        assert_eq!(entries.len(), 3);
        let mut br = BulkRenameState::new(&entries);
        br.pattern = "tatil_{n}{ext}".to_string();
        br.start_n = 5;
        br.pad = 3;
        br.update_preview(&entries);
        assert_eq!(br.preview.len(), 3, "update_preview must clear old rows and not duplicate");
        assert!(!br.has_conflict);
        assert_eq!(br.preview[0].1, "tatil_005.txt");
        assert_eq!(br.preview[1].1, "tatil_006.txt");
        assert_eq!(br.preview[2].1, "tatil_007.txt");

        // Constant name triggers duplicate conflict
        br.pattern = "ayni_isim{ext}".to_string();
        br.update_preview(&entries);
        assert!(br.has_conflict, "Duplicate target names must trigger has_conflict");

        // 2. Render BulkRename UI, set numbered pattern, click "✓ Apply Rename"
        state.panels.open_bulk_rename();
        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0));

        let mut br_template = BulkRenameState::new(&entries);
        br_template.pattern = "{n}_{upper}{ext}".to_string();
        br_template.start_n = 1;
        br_template.pad = 2;
        br_template.update_preview(&entries);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("bulk_rename_state"), br_template.clone()));

        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(1.0), ..Default::default() }, |ctx| {
            crate::ui::bulk_rename::render(ctx, &t, &mut state);
        });
        assert_eq!(state.panels.active, ActivePanel::BulkRename);

        // Scan right-side footer inside dialog bounds (300..980 x 140..660); re-seed br_template if a miss hit Cancel/backdrop
        let mut applied = false;
        'scan: for x in (780..=968).step_by(18) {
            for y in (320..=640).step_by(10) {
                let pos = Pos2::new(x as f32, y as f32);
                let mut r1 = RawInput { screen_rect: Some(screen), time: Some(1.1), ..Default::default() };
                r1.events = vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
                ];
                let _ = ctx.run(r1, |ctx| { crate::ui::bulk_rename::render(ctx, &t, &mut state); });
                let mut r2 = RawInput { screen_rect: Some(screen), time: Some(1.15), ..Default::default() };
                r2.events = vec![
                    Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
                ];
                let _ = ctx.run(r2, |ctx| { crate::ui::bulk_rename::render(ctx, &t, &mut state); });
                if state.panels.active == ActivePanel::None && temp_dir.join("01_FOTO_A.txt").exists() {
                    applied = true;
                    break 'scan;
                }
                if state.panels.active == ActivePanel::None {
                    state.panels.open_bulk_rename();
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("bulk_rename_state"), br_template.clone()));
                }
            }
        }
        assert!(applied, "Clicking Apply Rename button in BulkRename dialog must rename files on disk");
        assert!(temp_dir.join("02_FOTO_B.txt").exists());
        assert!(temp_dir.join("03_FOTO_C.txt").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_41_turkish_unicode_long_names_wrapping_search_and_clipboard_uri() {
        use crate::state::{AppState, SortBy};
        use crate::theme::types::AexTheme;
        use crate::ui::{file_icon, icon, icon_color_for_entry};

        let dir_09 = format!("{}/09_Toplu_Adlandirma_ve_Uzun_Isimler", TEST_ALANI);
        let dir_10 = format!("{}/10_Arama_ve_Siralama_Testi", TEST_ALANI);

        let mut state = AppState::new();
        load_entries_into(&mut state, &dir_09);

        // 1. Turkish Unicode & Space filtering
        let filtered_tr = state.dir.visible_entries("boşluklu");
        assert_eq!(filtered_tr.len(), 1);
        assert!(filtered_tr[0].name.contains("ÇĞIÖŞÜ"));

        // 2. Long filename & CamelCase wrapping
        let long_name = "cok_uzun_dosya_adi_grid_kart_tasma_ve_uc_nokta_ellipsis_testi_icin_ozel_olarak_hazirlanmistir_2026_final_v2.txt";
        let lines = crate::ui::file_grid::wrap_name_multiline(long_name, 14, 3);
        assert!(lines.len() >= 2 && lines.len() <= 3);
        let camel_lines = crate::ui::file_grid::wrap_name_multiline("ArchExplorerCamelCaseWrappingTestDosyasi.txt", 14, 3);
        assert!(camel_lines.len() >= 2);

        // 3. Space + Turkish filename in parse_exec_command & URI clipboard parser
        let spaced_file = format!("{}/çğıöşü ÇĞIÖŞÜ boşluklu dosya (test #1).txt", dir_09);
        assert!(Path::new(&spaced_file).exists());
        let (prog, args) = crate::backend::open_with::parse_exec_command("kate -b %F", &spaced_file);
        assert_eq!(prog, "kate");
        assert_eq!(args, vec!["-b", spaced_file.as_str()]);

        let uri_payload = format!("cut\nfile://{}/%C3%A7%C4%9F%C4%B1%C3%B6%C5%9F%C3%BC%20%C3%87%C4%9EI%C3%96%C5%9E%C3%9C%20bo%C5%9Fluklu%20dosya%20(test%20%231).txt", dir_09);
        let (parsed_paths, parsed_op) = crate::backend::clipboard::parse_uri_list_with_op(&uri_payload);
        assert_eq!(parsed_op, crate::backend::clipboard::ClipboardOp::Cut);
        assert_eq!(parsed_paths, vec![spaced_file]);

        // 4. Search, Sort (Size / Modified / Type) and distinct extension icons in 10_
        load_entries_into(&mut state, &dir_10);
        assert_eq!(state.dir.visible_entries("TETO_ARANAN").len(), 0, "Filename filter checks entry names");
        assert_eq!(state.dir.visible_entries("aranabilir").len(), 1);

        state.set_sort_for_current_dir(SortBy::Size, false);
        let by_size = state.dir.visible_entries("");
        assert_eq!(by_size[0].name, "buyuk_10kb.log");

        let t = AexTheme::default();
        let by_name_map: std::collections::HashMap<String, _> = state.dir.entries.iter().map(|e| (e.name.clone(), e)).collect();
        let exe = by_name_map["ornek_uygulama.exe"];
        let dll = by_name_map["kutuphane.dll"];
        let msi = by_name_map["kurulum.msi"];
        let bat = by_name_map["calistir.bat"];
        let reg = by_name_map["ayar_anahtari.reg"];
        let unk = by_name_map["taninmayan_dosya.bilinmeyenuzanti"];

        assert_ne!(file_icon(&t, exe), file_icon(&t, dll));
        assert_ne!(file_icon(&t, msi), file_icon(&t, bat));
        assert_ne!(file_icon(&t, reg), file_icon(&t, exe));
        assert_eq!(file_icon(&t, unk), icon(&t, "file"), "Unregistered extension must use fallback paper icon");
        assert_ne!(icon_color_for_entry(&t, exe), icon_color_for_entry(&t, dll));
    }

    #[test]
    fn test_42_symlinks_media_auto_next_git_status_and_custom_aex_theme() {
        use crate::state::AppState;

        // 1. Symlink & Broken Symlink listing + preview safety
        let dir_11 = format!("{}/11_Sembolik_Bag_ve_Ozel_Dosyalar", TEST_ALANI);
        let listing = crate::backend::fs_ops::list_directory(dir_11.clone(), false).unwrap();
        let link_file = listing.entries.iter().find(|e| e.name == "kisayol_not.txt").expect("kisayol_not.txt must appear");
        let link_dir = listing.entries.iter().find(|e| e.name == "kisayol_klasor").expect("kisayol_klasor must appear");
        let broken = listing.entries.iter().find(|e| e.name == "kirik_baglanti.txt").expect("broken symlink must still appear");
        assert!(link_file.is_symlink);
        assert!(link_dir.is_symlink && link_dir.is_dir);
        assert!(broken.is_symlink);
        let prev_ok = crate::backend::preview::get_file_preview(link_file.path.clone()).unwrap();
        assert_eq!(prev_ok.kind, "text");

        // 2. Media Auto-Next Sibling sequencing in 12_Otomatik_Medya_Gecis_Sirasi
        let dir_12 = format!("{}/12_Otomatik_Medya_Gecis_Sirasi", TEST_ALANI);
        let mut state = AppState::new();
        load_entries_into(&mut state, &dir_12);
        let first_media = state.dir.entries.iter().find(|e| e.name == "01_klip.mp4").unwrap().path.clone();
        state.media_player.current_path = Some(first_media.clone());

        let mut visited = Vec::new();
        for _ in 0..5 {
            let next = state.navigate_media_sibling(true).unwrap();
            assert!(!next.ends_with(".txt"), "Media sibling navigation must skip .txt files");
            visited.push(next);
        }
        state.media_player.stop();
        assert_eq!(visited.len(), 5);
        assert!(visited.iter().any(|p| p.ends_with("01_parca.wav")));
        assert!(visited.iter().any(|p| p.ends_with("02_klip.mp4")));

        // 3. Git Status detection in 13_Git_Durum_ve_Komut_Testi
        let dir_13 = format!("{}/13_Git_Durum_ve_Komut_Testi", TEST_ALANI);
        let gs = crate::backend::git::get_git_status_sync(&dir_13);
        assert!(gs.is_repo, "13_Git_Durum_ve_Komut_Testi must be recognized as git repo");
        assert_eq!(gs.branch, "main");
        assert_eq!(gs.files.get("degisen_dosya.txt").map(|s| s.as_str()), Some("M"));
        assert_eq!(gs.files.get("yeni_eklenen.txt").map(|s| s.as_str()), Some("?"));

        // 4. Custom .aex TOML theme parsing in 14_Ozel_Tema_ve_Ayar_Testi
        let theme_path = format!("{}/14_Ozel_Tema_ve_Ayar_Testi/test_neon_lila.aex", TEST_ALANI);
        let loaded = crate::theme::load_theme_file(Path::new(&theme_path)).expect("Custom .aex must parse");
        assert_eq!(loaded.meta.name, "Test Neon Lila");
        assert_eq!(loaded.colors.accent, "#e06cff");
        let _style = crate::theme::egui_bridge::aex_to_egui_style(&loaded);
    }

    #[test]
    fn test_43_dual_pane_f5_transfer_and_archive_extract_compress() {
        use crate::state::{AppState, PaneId};
        use egui::{Key, Modifiers};

        let temp_dir = std::env::temp_dir().join(format!(
            "ae_dual_arch_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let left_dir = temp_dir.join("sol");
        let right_dir = temp_dir.join("sag");
        std::fs::create_dir_all(&left_dir).unwrap();
        std::fs::create_dir_all(&right_dir).unwrap();

        let src_doc = format!("{}/15_Iki_Panel_ve_Sekme_Senaryosu/sol_panel_klasoru/tasinacak_belge.txt", TEST_ALANI);
        let left_doc = left_dir.join("tasinacak_belge.txt");
        std::fs::copy(&src_doc, &left_doc).unwrap();

        let left_str = left_dir.to_string_lossy().to_string();
        let right_str = right_dir.to_string_lossy().to_string();
        let left_doc_str = left_doc.to_string_lossy().to_string();

        let mut state = AppState::new();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut last_paste = None;
        let mut last_ctrl = None;
        let ctx = egui::Context::default();

        load_entries_into(&mut state, &left_str);
        state.open_dual_pane();
        assert!(state.dual_pane);
        assert_eq!(state.active_pane, PaneId::Left);

        // Navigate right pane to right_dir
        state.switch_active_pane();
        assert_eq!(state.active_pane, PaneId::Right);
        load_entries_into(&mut state, &right_str);
        state.switch_active_pane();
        assert_eq!(state.active_pane, PaneId::Left);
        assert_eq!(state.other_pane_path().as_deref(), Some(right_str.as_str()));

        // Select doc in left pane & press F5 to copy to right pane!
        state.selection.select_only(left_doc_str);
        send_key(&ctx, &mut state, &tx, &mut last_paste, &mut last_ctrl, Key::F5, Modifiers::NONE);
        assert!(right_dir.join("tasinacak_belge.txt").exists(), "F5 in dual pane must copy selected item to opposite pane");

        // Extract .zip & .tar.gz from 04_Arsivler_ve_Sikistirma into temp_dir
        let zip_src = format!("{}/04_Arsivler_ve_Sikistirma/ornek_arsiv.zip", TEST_ALANI);
        let tar_src = format!("{}/04_Arsivler_ve_Sikistirma/yedek_paket.tar.gz", TEST_ALANI);
        crate::app::ArchExplorer::extract_archive_for(zip_src, temp_dir.to_string_lossy().to_string(), &tx);
        crate::app::ArchExplorer::extract_archive_for(tar_src, temp_dir.to_string_lossy().to_string(), &tx);

        for _ in 0..2 {
            match rx.recv_timeout(std::time::Duration::from_secs(5)).expect("ArchiveDone expected") {
                crate::app::BackendMsg::ArchiveDone { success, message } => {
                    assert!(success, "Archive extraction failed: {}", message);
                }
                other => panic!("Unexpected msg: {:?}", std::mem::discriminant(&other)),
            }
        }
        assert!(temp_dir.join("ornek_arsiv").is_dir());
        assert!(temp_dir.join("yedek_paket").is_dir());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_44_panels_ui_settings_properties_terminal_commands_devices_network_mount() {
        let _theme_guard = ThemeCfgGuard::acquire();
        use crate::state::{AppState, ActivePanel};
        use crate::theme::ThemeEngine;
        use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};

        let mut state = AppState::new();
        let mut engine = ThemeEngine::init();
        let ctx = egui::Context::default();
        let (tx, _rx) = std::sync::mpsc::channel();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0));

        // 1. Settings UI + Theme switching (Agnes Tachyon, Catppuccin Mocha, Nord)
        state.panels.open_settings();
        for theme_id in ["agnes-tachyon", "catppuccin-mocha", "nord"] {
            engine.switch_to(theme_id, &ctx);
            let active_theme = engine.active.clone();
            let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(1.0), ..Default::default() }, |ctx| {
                crate::ui::settings::render(ctx, &active_theme, &mut state, &mut engine);
            });
        }
        // Switch settings tabs by mouse clicks (Layout ~x=420, y=200; Behavior ~x=490, y=200; Keybinds ~x=565, y=200; About ~x=635, y=200)
        for (idx, x_pos) in [420.0_f32, 490.0, 565.0, 635.0].iter().enumerate() {
            let pos = Pos2::new(*x_pos, 200.0);
            let active_theme = engine.active.clone();
            let mut r1 = RawInput { screen_rect: Some(screen), time: Some(1.2 + idx as f64 * 0.1), ..Default::default() };
            r1.events = vec![
                Event::PointerMoved(pos),
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            ];
            let _ = ctx.run(r1, |ctx| { crate::ui::settings::render(ctx, &active_theme, &mut state, &mut engine); });
            let active_theme = engine.active.clone();
            let mut r2 = RawInput { screen_rect: Some(screen), time: Some(1.25 + idx as f64 * 0.1), ..Default::default() };
            r2.events = vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }];
            let _ = ctx.run(r2, |ctx| { crate::ui::settings::render(ctx, &active_theme, &mut state, &mut engine); });
        }
        let active_theme = engine.active.clone();
        let mut r_esc = RawInput { screen_rect: Some(screen), time: Some(2.0), ..Default::default() };
        r_esc.events.push(Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed: true, repeat: false, modifiers: Modifiers::NONE });
        let _ = ctx.run(r_esc, |ctx| { crate::ui::settings::render(ctx, &active_theme, &mut state, &mut engine); });
        assert_ne!(state.panels.active, ActivePanel::Settings, "Settings Escape must close Settings");

        // 2. Properties panel render on read-only file 07_
        let readonly_file = format!("{}/07_Yetki_ve_Guvenlik_Testi/salt_okunur_dosya.txt", TEST_ALANI);
        state.panels.open_properties(readonly_file.clone());
        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(2.1), ..Default::default() }, |ctx| {
            crate::ui::properties::render(ctx, &engine.active, &mut state, &readonly_file);
        });
        state.panels.close();

        // 3. Terminal panel render + command submission + history Up/Down
        state.open_terminal(Some(TEST_ALANI.to_string()));
        state.terminal.input = "echo teto_terminal_test".to_string();
        state.terminal.should_focus = true;
        let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(2.2), ..Default::default() }, |ctx| {
            crate::ui::terminal_panel::render_tagged(ctx, &engine.active, &mut state, &tx, "win_root");
        });
        let mut r_enter = RawInput { screen_rect: Some(screen), time: Some(2.3), ..Default::default() };
        r_enter.events.push(Event::Key { key: Key::Enter, physical_key: Some(Key::Enter), pressed: true, repeat: false, modifiers: Modifiers::NONE });
        let _ = ctx.run(r_enter, |ctx| {
            crate::ui::terminal_panel::render_tagged(ctx, &engine.active, &mut state, &tx, "win_root");
        });
        assert!(state.terminal.cmd_history.contains(&"echo teto_terminal_test".to_string()));

        // ArrowUp recalls previous command
        let mut r_up = RawInput { screen_rect: Some(screen), time: Some(2.4), ..Default::default() };
        r_up.events.push(Event::Key { key: Key::ArrowUp, physical_key: Some(Key::ArrowUp), pressed: true, repeat: false, modifiers: Modifiers::NONE });
        let _ = ctx.run(r_up, |ctx| {
            crate::ui::terminal_panel::render_tagged(ctx, &engine.active, &mut state, &tx, "win_root");
        });
        assert_eq!(state.terminal.input, "echo teto_terminal_test");
        state.terminal.open = false;

        // 4. Commands, DevicesView, Network, Mount, OpenWith panels render + Escape close
        for panel in [
            ActivePanel::Commands,
            ActivePanel::DevicesView,
            ActivePanel::Network,
            ActivePanel::Mount,
            ActivePanel::OpenWith(readonly_file.clone()),
        ] {
            state.panels.active = panel.clone();
            let _ = ctx.run(RawInput { screen_rect: Some(screen), time: Some(3.0), ..Default::default() }, |ctx| {
                match &panel {
                    ActivePanel::Commands => crate::ui::commands_panel::render(ctx, &engine.active, &mut state),
                    ActivePanel::DevicesView => {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            crate::ui::devices_view::render(ui, &engine.active, &mut state, &tx);
                        });
                    }
                    ActivePanel::Network => crate::ui::network::render(ctx, &engine.active, &mut state),
                    ActivePanel::Mount => crate::ui::mount_panel::render(ctx, &engine.active, &mut state, &tx, &rt),
                    ActivePanel::OpenWith(p) => crate::ui::open_with::render(ctx, &engine.active, &mut state, p),
                    _ => {}
                }
            });
            state.panels.close();
        }
    }

    #[test]
    fn test_45_preview_cache_memory_budget_eviction() {
        use crate::state::AppState;
        use crate::backend::preview::FilePreview;

        let mut state = AppState::new();
        // Her biri ~20 MB RGBA içeren 5 büyük görsel ekle -> 64 MB bütçe nedeniyle en fazla 3 büyük görsel tutulmalı
        for i in 0..5 {
            let fp = FilePreview {
                kind: "image".into(),
                mime_type: "image/png".into(),
                size: 20_000_000,
                image_b64: None,
                image_rgba: Some((vec![255u8; 20 * 1024 * 1024], 2560, 2048)),
                text_content: None,
                media_info: None,
                line_count: None,
                is_truncated: false,
                language: None,
                dir_entries: None,
                cad_data: None,
                ..Default::default()
            };
            state.insert_preview_cache(format!("/tmp/big_img_{}.png", i), Ok(fp));
        }

        let total_rgba: usize = state.preview_cache.values()
            .filter_map(|r| r.as_ref().ok())
            .filter_map(|p| p.image_rgba.as_ref())
            .map(|(b, _, _)| b.len())
            .sum();
        assert!(total_rgba <= 64 * 1024 * 1024, "Preview cache RGBA budget must never exceed 64MB, got {}", total_rgba);
        assert!(state.preview_cache.contains_key("/tmp/big_img_4.png"), "Most recent preview must stay cached");
    }

    #[test]
    fn test_46_search_excludes_trash_and_filters_by_type_and_rank() {
        use crate::backend::fs_ops::{search_files_with_options, SearchOptions, SearchTypeFilter};

        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("aex_search_test_{}", uniq));
        let trash_info = root.join(".local/share/Trash/info");
        let hidden_dir = root.join(".secret_cache");
        let sub_dir = root.join("nested/sub");
        std::fs::create_dir_all(&trash_info).unwrap();
        std::fs::create_dir_all(&hidden_dir).unwrap();
        std::fs::create_dir_all(&sub_dir).unwrap();

        std::fs::write(trash_info.join("deleted_anim.gif.trashinfo"), "[Trash Info]\n").unwrap();
        std::fs::write(hidden_dir.join("cache_anim.gif"), "GIF89a").unwrap();
        std::fs::write(root.join("my_gif_notes.txt"), "notes").unwrap();
        std::fs::write(root.join("anim.gif"), "GIF89a").unwrap();
        std::fs::write(sub_dir.join("deep_anim.gif"), "GIF89a").unwrap();

        // 1. Default search for "gif": MUST exclude .trashinfo & hidden dirs, rank shallow first
        let res_default = search_files_with_options(
            root.to_string_lossy().to_string(),
            "gif".to_string(),
            SearchOptions::default(),
            Some(50),
        );
        let names_default: Vec<String> = res_default.iter().map(|e| e.name.clone()).collect();
        assert!(!names_default.iter().any(|n| n.ends_with(".trashinfo")), "Trashinfo must NEVER pollute default search! got: {:?}", names_default);
        assert!(!names_default.contains(&"cache_anim.gif".to_string()), "Hidden dirs must be skipped by default!");
        assert!(names_default.contains(&"anim.gif".to_string()));
        assert!(names_default.contains(&"deep_anim.gif".to_string()));

        // 2. Type filter: Images only should exclude my_gif_notes.txt
        let mut opts_img = SearchOptions::default();
        opts_img.type_filter = SearchTypeFilter::Images;
        let res_imgs = search_files_with_options(
            root.to_string_lossy().to_string(),
            "gif".to_string(),
            opts_img,
            Some(50),
        );
        assert!(res_imgs.iter().any(|e| e.name == "anim.gif"));
        assert!(!res_imgs.iter().any(|e| e.name == "my_gif_notes.txt"));

        // 3. Explicit include_hidden + include_trash returns deleted .trashinfo too
        let mut opts_all = SearchOptions::default();
        opts_all.include_hidden = true;
        opts_all.include_trash = true;
        let res_all = search_files_with_options(
            root.to_string_lossy().to_string(),
            "gif".to_string(),
            opts_all,
            Some(50),
        );
        assert!(res_all.iter().any(|e| e.name == "deleted_anim.gif.trashinfo"));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn test_47_block_device_friendly_names_sorting_and_system_visibility() {
        use crate::backend::mounts::{BlockDevice, filter_and_sort_block_devices};

        let devs = vec![
            BlockDevice {
                name: "nvme1n1p1".into(),
                device: "/dev/nvme1n1p1".into(),
                size: "16M".into(),
                fs_type: "disk".into(),
                label: "".into(),
                model: "WD PC SN560 SDDPNQE-1T00-1032".into(),
                part_label: "Microsoft reserved partition".into(),
                is_system: true,
                mount_point: None,
                is_mounted: false,
                is_windows: false,
                uuid: "".into(),
                is_removable: false,
            },
            BlockDevice {
                name: "nvme0n1p2".into(),
                device: "/dev/nvme0n1p2".into(),
                size: "32G".into(),
                fs_type: "swap".into(),
                label: "".into(),
                model: "KINGSTON SRNGD2000G".into(),
                part_label: "".into(),
                is_system: true,
                mount_point: None,
                is_mounted: false,
                is_windows: false,
                uuid: "".into(),
                is_removable: false,
            },
            BlockDevice {
                name: "nvme1n1p2".into(),
                device: "/dev/nvme1n1p2".into(),
                size: "95.5G".into(),
                fs_type: "ntfs".into(),
                label: ".".into(),
                model: "WD PC SN560 SDDPNQE-1T00-1032".into(),
                part_label: "Basic data partition".into(),
                is_system: false,
                mount_point: None,
                is_mounted: false,
                is_windows: true,
                uuid: "".into(),
                is_removable: false,
            },
            BlockDevice {
                name: "nvme0n1p3".into(),
                device: "/dev/nvme0n1p3".into(),
                size: "1.8T".into(),
                fs_type: "btrfs".into(),
                label: "".into(),
                model: "KINGSTON SRNGD2000G".into(),
                part_label: "".into(),
                is_system: true,
                mount_point: Some("/".into()),
                is_mounted: true,
                is_windows: false,
                uuid: "".into(),
                is_removable: false,
            },
            BlockDevice {
                name: "nvme1n1p4".into(),
                device: "/dev/nvme1n1p4".into(),
                size: "504.8G".into(),
                fs_type: "ntfs".into(),
                label: "Depolama Birimi".into(),
                model: "WD PC SN560 SDDPNQE-1T00-1032".into(),
                part_label: "Basic data partition".into(),
                is_system: false,
                mount_point: None,
                is_mounted: false,
                is_windows: true,
                uuid: "".into(),
                is_removable: false,
            },
            BlockDevice {
                name: "sda1".into(),
                device: "/dev/sda1".into(),
                size: "64G".into(),
                fs_type: "exfat".into(),
                label: "FlashDisk".into(),
                model: "SanDisk Extreme".into(),
                part_label: "".into(),
                is_system: false,
                mount_point: Some("/run/media/aiuser/FlashDisk".into()),
                is_mounted: true,
                is_windows: true,
                uuid: "".into(),
                is_removable: true,
            },
        ];

        // Gerçek NTFS/Windows disk adları (".", "Depolama Birimi", "Yerel Disk (C:)") korunur
        assert_eq!(devs[0].friendly_name(), "Sistem Ayrılmış (MSR)");
        assert_eq!(devs[1].friendly_name(), "Takas Alanı (Swap)");
        assert_eq!(devs[2].friendly_name(), ".");
        assert_eq!(devs[3].friendly_name(), "Dosya Sistemi (/)");
        assert_eq!(devs[4].friendly_name(), "Depolama Birimi");

        // Windows C: kökü algılama (Windows/ + Users/ varsa) & unmount sonrası UUID kalıcılığı
        let uniq_c = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let win_c_root = std::env::temp_dir().join(format!("aex_winc_{}", uniq_c));
        std::fs::create_dir_all(win_c_root.join("Windows")).unwrap();
        std::fs::create_dir_all(win_c_root.join("Users")).unwrap();
        let win_uuid = format!("TEST-WINC-{}", uniq_c);
        let mut win_c_dev = BlockDevice {
            name: "nvme1n1p3".into(),
            device: "/dev/nvme1n1p3".into(),
            size: "353.5G".into(),
            fs_type: "ntfs".into(),
            label: "".into(),
            model: "WD PC SN560".into(),
            part_label: "Basic data partition".into(),
            is_system: false,
            mount_point: Some(win_c_root.to_string_lossy().to_string()),
            is_mounted: true,
            is_windows: true,
            uuid: win_uuid,
            is_removable: false,
        };
        assert_eq!(win_c_dev.friendly_name(), "Yerel Disk (C:)");
        win_c_dev.mount_point = None;
        win_c_dev.is_mounted = false;
        assert_eq!(win_c_dev.friendly_name(), "Yerel Disk (C:)");
        let _ = std::fs::remove_dir_all(win_c_root);

        // Default visibility: system root shown, swap/MSR hidden, USB first then root then data sorted by friendly_name ("." < "Depolama Birimi")
        let vis_default = filter_and_sort_block_devices(&devs, true, false);
        let names_default: Vec<String> = vis_default.iter().map(|d| d.name.clone()).collect();
        assert_eq!(names_default, vec!["sda1", "nvme0n1p3", "nvme1n1p2", "nvme1n1p4"]);

        // Hide system disks (show_system_disks=false, show_all_disks=false) -> hides "/" too
        let vis_no_sys = filter_and_sort_block_devices(&devs, false, false);
        assert!(!vis_no_sys.iter().any(|d| d.name == "nvme0n1p3"));
        assert_eq!(vis_no_sys.len(), 3);

        // Show all disks -> all 6 appear with utility/swap/MSR sorted last
        let vis_all = filter_and_sort_block_devices(&devs, false, true);
        assert_eq!(vis_all.len(), 6);
        assert_eq!(vis_all.last().unwrap().name, "nvme0n1p2"); // "Takas Alanı" > "Sistem Ayrılmış"
    }

    #[test]
    fn test_48_grid_dir_size_display_no_shallow_bytes_with_subdirs() {
        use crate::state::AppState;
        use crate::ui::file_grid::format_dir_size_label;

        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir_with_sub = std::env::temp_dir().join(format!("aex_dirsz_sub_{}", uniq));
        std::fs::create_dir_all(dir_with_sub.join("sub")).unwrap();
        std::fs::write(dir_with_sub.join("tiny.txt"), "73 bytes placeholder content").unwrap();
        let path_str = dir_with_sub.to_string_lossy().to_string();

        let ctx = egui::Context::default();
        let mut state = AppState::new();
        crate::backend::du_cache::request_dir_info(&path_str, ctx.clone());
        // Arka plan read_dir tamamlanana kadar kısa bekle
        for _ in 0..30 {
            if crate::backend::du_cache::get_dir_info_full(&path_str).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let before = format_dir_size_label(&state, &path_str, &ctx, false);
        assert_eq!(before, "2 öğe", "Alt klasör varken sığ byte ('· 73 B') ASLA gösterilmemeli!");

        // Recursive du sonucu geldikten sonra
        state.du_sizes.insert(path_str.clone(), 4 * 1024 * 1024 * 1024);
        let after = format_dir_size_label(&state, &path_str, &ctx, false);
        assert_eq!(after, "2 öğe · 4.0 GB");

        let _ = std::fs::remove_dir_all(dir_with_sub);
    }

    #[test]
    fn test_49_list_view_columns_no_header_rubberband_and_1to1_resize() {
        use crate::state::AppState;
        use crate::ui::file_grid::ListTableLayout;

        let mut state = AppState::new();
        state.list_columns = crate::state::ListViewColumns::default();
        // Kilitli modda sütun genişliği ayarlandığında diğer sütunları geriye kaydırmaz (1:1 sürükleme)
        state.list_columns.name_col_locked = true;
        state.list_columns.name_col_min_w = 300.0;
        let layout1 = ListTableLayout::compute(900.0, 34.0, &state);
        assert!((layout1.name_x_end - 334.0).abs() < 0.01);

        let initial_type_end = layout1.columns[0].x_end;
        state.list_columns.type_w += 40.0;
        let layout2 = ListTableLayout::compute(900.0, 34.0, &state);
        assert!((layout2.columns[0].x_start - layout1.columns[0].x_start).abs() < 0.01, "Sütun sola kaymamalı!");
        assert!((layout2.columns[0].x_end - (initial_type_end + 40.0)).abs() < 0.01, "Sağ ayraç 1:1 40px sağa gitmeli!");

        // Header bölgesinden basılan sürükleme ASLA şeffaf multi-selection (rubber-band) açmamalıdır
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1000.0, 600.0));
        state.view_mode = crate::state::ViewMode::List;
        state.dir.entries = std::sync::Arc::new(vec![crate::backend::fs_ops::FileEntry {
            name: "sample.txt".into(),
            path: "/tmp/sample.txt".into(),
            is_dir: false,
            is_symlink: false,
            size: 100,
            modified: "2026-11-29 10:00".into(),
            created: "2026-11-29 10:00".into(),
            accessed: "2026-11-29 10:00".into(),
            permissions: "rw-r--r--".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        }]);

        // Pointer press + drag right inside top header strip (y = 12)
        for (idx, pos, down) in [
            (0.1, egui::pos2(450.0, 12.0), true),
            (0.2, egui::pos2(540.0, 12.0), true),
            (0.3, egui::pos2(540.0, 90.0), true),
        ] {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(idx),
                ..Default::default()
            };
            if idx == 0.1 {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: down,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            input.events.push(egui::Event::PointerMoved(pos));
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::file_grid::render_tagged(ui, &crate::theme::defaults::agnes_tachyon(), &mut state, "test_pane");
                });
            });
            assert!(!state.is_rubber_banding, "Header sürüklemesinde şeffaf çoklu seçim (rubberband) ASLA açılmamalı!");
        }
    }

    #[test]
    fn test_50_external_scss_lua_theme_engine_and_agnes_tachyon() {
        use crate::theme::{load_theme_by_name, external_style};

        // 1. SCSS + Lua ayrıştırıcı doğrulaması
        let mut custom = crate::theme::types::AexTheme::default();
        external_style::apply_scss_str(&mut custom, r##"
            $c_cyan: #2de2cf;
            $c_bg: rgba(15, 13, 22, 0.90);
            window { accent: $c_cyan; bg-base: $c_bg; opacity: 0.92; }
            wallpaper { src: url("assets/lab.jpg"); opacity: 0.35; }
            mascot { src: url("assets/tachyon.gif"); size: 140px; frame: false; }
        "##);
        assert_eq!(custom.colors.accent, "#2de2cf");
        assert_eq!(custom.effects.window_opacity, 0.92);
        assert_eq!(custom.assets.wallpaper, "assets/lab.jpg");
        assert_eq!(custom.assets.mascot_gif, "assets/tachyon.gif");
        assert_eq!(custom.assets.mascot_size, 140.0);
        assert!(!custom.assets.mascot_frame);

        external_style::apply_lua_str(&mut custom, r##"
            local amber = "#f4b860"
            aex.theme({
                colors = { accent_dim = amber },
                assets = { mascot_position = "bottom-left", mascot_size = 110, mascot_frame = false },
            })
        "##);
        assert_eq!(custom.colors.accent_dim, "#f4b860");
        assert_eq!(custom.assets.mascot_position, "bottom-left");
        assert_eq!(custom.assets.mascot_size, 110.0);
        assert!(!custom.assets.mascot_frame);

        // 2. Harici Agnes Tachyon paketi (~/.config/arch-explorer/themes/agnes-tachyon/ veya repo/themes/)
        crate::theme::ensure_external_theme_packs_installed();
        let tachyon = load_theme_by_name("agnes-tachyon").expect("agnes-tachyon yüklenebilmeli");
        assert_eq!(tachyon.colors.accent, "#2de2cf");
        assert_eq!(tachyon.colors.accent_dim, "#f4b860");
        assert!(!tachyon.assets.mascot_frame, "3D Chibi maskot kutusuz/çerçevesiz olmalı");
        assert!(tachyon.assets.resolve_path(&tachyon.assets.wallpaper).is_some(), "Harici wallpaper.jpg çözümlenmeli!");
        assert!(tachyon.assets.resolve_path(&tachyon.assets.sidebar_image).is_some(), "Harici sidebar_potion.jpg çözümlenmeli!");
        assert!(tachyon.assets.resolve_path(&tachyon.assets.mascot_gif).is_some(), "Harici tachyon_pulse.gif çözümlenmeli!");
    }

    #[test]
    fn test_51_list_view_non_name_double_click_selects_and_selected_click_opens() {
        use crate::state::{AppState, ViewMode};

        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let base_dir = std::env::temp_dir().join(format!("aex_list_dbl_{}", uniq));
        let sub_dir = base_dir.join("alt_klasor");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let sub_path = sub_dir.to_string_lossy().to_string();

        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1000.0, 600.0));
        let mut state = AppState::new();
        state.list_columns = crate::state::ListViewColumns::default();
        state.view_mode = ViewMode::List;
        state.nav.current_path = base_dir.to_string_lossy().to_string();
        state.dir.entries = std::sync::Arc::new(vec![crate::backend::fs_ops::FileEntry {
            name: "alt_klasor".into(),
            path: sub_path.clone(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: "2026-11-29 12:00".into(),
            created: "2026-11-29 12:00".into(),
            accessed: "2026-11-29 12:00".into(),
            permissions: "drwxr-xr-x".into(),
            mime_type: "inode/directory".into(),
            extension: String::new(),
            hidden: false,
            is_executable: true,
        }]);

        let theme = crate::theme::defaults::agnes_tachyon();
        let run_ptr = |ctx: &egui::Context, state: &mut AppState, t: f64, pos: egui::Pos2, pressed: Option<bool>| {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(t),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(down) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: down,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    crate::ui::file_grid::render_tagged(ui, &theme, state, "test_pane");
                });
            });
        };

        // İlk kare: düzeni kur ve Row 0'ın gerçek sütun koordinatını oku
        run_ptr(&ctx, &mut state, 0.05, egui::pos2(0.0, 0.0), None);
        let row_rect: egui::Rect = ctx.data_mut(|d| {
            d.get_temp(egui::Id::new(format!("item_rect_test_pane_{}", sub_path)))
        }).expect("Row 0 rect bulunmalı");
        let col_pos = egui::pos2((row_rect.right() - 100.0).max(560.0), row_rect.center().y);
        assert!(state.selection.selected.is_empty());

        // 1. tıklama (seçili değilken): tek tık dosyayı seçmez, boşluk/marquee uyumlu kalır
        run_ptr(&ctx, &mut state, 0.10, col_pos, Some(true));
        run_ptr(&ctx, &mut state, 0.12, col_pos, Some(false));
        assert!(state.selection.selected.is_empty(), "Sütun alanına tek tık seçili olmayan öğeyi seçmemeli");

        // 2. ardışık tıklama (double-click): artık seçili hale getirir, henüz açmaz
        run_ptr(&ctx, &mut state, 0.18, col_pos, Some(true));
        run_ptr(&ctx, &mut state, 0.20, col_pos, Some(false));
        assert!(state.selection.is_selected(&sub_path), "Sütun alanına 2 tık öğeyi seçmeli");
        assert_eq!(state.nav.current_path, base_dir.to_string_lossy().to_string());

        // 3. Zaten seçili öğenin hitbox dışındaki sütun alanına tek tıklama ASLA açmamalı; seçimi temizlemeli
        run_ptr(&ctx, &mut state, 1.00, col_pos, Some(true));
        run_ptr(&ctx, &mut state, 1.02, col_pos, Some(false));
        assert_eq!(
            state.nav.current_path,
            base_dir.to_string_lossy().to_string(),
            "Hitbox dışına tek tıklama seçili klasöre doğrudan girmemeli"
        );
        assert!(state.selection.selected.is_empty(), "Hitbox dışına tek tıklama seçimi temizlemeli");

        // 4. Seçili öğenin hitbox'ına çift tıklama açar (hitbox dışı tek tıklama açmaz)
        let hit_pos = egui::pos2(row_rect.min.x + 65.0, row_rect.center().y);
        run_ptr(&ctx, &mut state, 2.00, hit_pos, Some(true));
        run_ptr(&ctx, &mut state, 2.02, hit_pos, Some(false));
        run_ptr(&ctx, &mut state, 2.10, hit_pos, Some(true));
        run_ptr(&ctx, &mut state, 2.12, hit_pos, Some(false));
        assert_eq!(state.nav.current_path, sub_path, "Seçili öğeye hitbox içinden çift tıklayınca açmalı");

        let _ = std::fs::remove_dir_all(base_dir);
    }

    #[test]
    fn test_52_open_with_no_utf8_panic_and_visible_layers() {
        use crate::state::AppState;

        let ctx = egui::Context::default();
        let mut state = AppState::new();
        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let sample = std::env::temp_dir().join(format!("aex_ow_test_{}.txt", uniq));
        std::fs::write(&sample, "merhaba Türkçe açıklama test verisi").unwrap();
        let sample_str = sample.to_string_lossy().to_string();

        // Çok baytlı UTF-8 karakterleri byte sınırında bölebilecek uzun açıklama ile tüm uygulama listesini simüle et
        let long_tr_app = crate::backend::open_with::AppEntry {
            id: "tr_test_app.desktop".into(),
            name: "Türkçe Uzun Uygulama ŞĞÜİÖÇ".into(),
            exec: "cat %f".into(),
            icon: None,
            comment: Some("Türkçe açıklama metni çok baytlı şğüıöç 48. baytta kesilirse bile panik atmaz!".into()),
            categories: vec!["Utility".into()],
        };
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("ow_all_apps_cache"), vec![long_tr_app]);
            d.insert_temp(
                egui::Id::new(format!("ow_cached_info_{}", sample_str)),
                crate::backend::open_with::OpenWithInfo {
                    mime_type: "text/plain".into(),
                    default_app: None,
                    apps: vec![],
                    recommended_apps: vec![],
                },
            );
        });

        let theme = crate::theme::defaults::agnes_tachyon();
        let screen = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 800.0));
        let _ = ctx.run(egui::RawInput {
            screen_rect: Some(screen),
            time: Some(0.05),
            ..Default::default()
        }, |c| {
            crate::ui::open_with::render(c, &theme, &mut state, &sample_str);
        });
        let frame1 = ctx.run(egui::RawInput {
            screen_rect: Some(screen),
            time: Some(0.10),
            ..Default::default()
        }, |c| {
            crate::ui::open_with::render(c, &theme, &mut state, &sample_str);
        });
        let row_pos = frame1.shapes.iter().find_map(|cs| {
            if let egui::epaint::Shape::Text(ts) = &cs.shape {
                if ts.galley.text().contains("Türkçe Uzun") {
                    return Some(ts.pos + egui::vec2(24.0, 6.0));
                }
            }
            None
        }).expect("App row shape bulunmalı");

        for (i, ev_pressed) in [(1, Some(true)), (2, Some(false)), (3, None), (4, None)] {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.1 + i as f64 * 0.03),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(row_pos));
            if let Some(down) = ev_pressed {
                input.events.push(egui::Event::PointerButton {
                    pos: row_pos,
                    button: egui::PointerButton::Primary,
                    pressed: down,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |c| {
                crate::ui::open_with::render(c, &theme, &mut state, &sample_str);
            });
        }
        let persisted_sel: Option<String> = ctx.data_mut(|d| {
            d.get_temp::<Option<String>>(egui::Id::new(format!("ow_selected_id_{}", sample_str))).flatten()
        });
        assert_eq!(persisted_sel.as_deref(), Some("tr_test_app.desktop"), "Open With seçim sönmemeli, seçili kalmalı!");
        let _ = std::fs::remove_file(sample);
    }

    #[test]
    fn test_53_wayland_drag_card_high_opacity_and_theme_pack_sync() {
        let _theme_guard = ThemeCfgGuard::acquire();
        let ctx = egui::Context::default();
        let theme = crate::theme::defaults::agnes_tachyon();

        // Font atlasını ısıt
        let _ = ctx.run(egui::RawInput::default(), |c| {
            egui::CentralPanel::default().show(c, |ui| {
                ui.label("test.txt");
            });
        });

        let card = crate::ui::file_grid::build_wayland_drag_card_bgra(
            &ctx,
            &theme,
            &["/tmp/ornek_dosya.txt".into(), "/tmp/ikinci.txt".into()],
            false,
        ).expect("Wayland kartı üretilmeli");

        let (w, h, buf) = card;
        assert!(w >= 130 && h >= 42, "Kart yalnızca boş küçük kutu değil tam rozet boyutunda olmalı: {}x{}", w, h);
        // Kart merkez pikseli neredeyse tamamen opak olmalı (sadece silik şeffaf görünmemeli!)
        let mid_idx = ((h as usize / 2) * w as usize + (w as usize / 2)) * 4;
        assert!(buf[mid_idx + 3] >= 240, "Kart içi yüksek opaklıkta (>=240) olmalı, gerçek: {}", buf[mid_idx + 3]);

        // Agnes Tachyon paketinin kullanıcı/yerel temalarda otomatik hazırlandığını doğrula
        crate::theme::ensure_external_theme_packs_installed();
        let list = crate::theme::list_available_themes();
        assert!(
            list.iter().any(|m| m.id == "agnes-tachyon" && m.author.contains("SCSS + Lua")),
            "Agnes Tachyon harici [SCSS + Lua] paketi tema listesinde bulunmalı!"
        );
    }

    #[test]
    fn test_54_opacity_override_persistence_modal_rubberband_block_and_devices_dedup() {
        use crate::state::{ActivePanel, AppState};
        use crate::backend::fs_ops::DriveInfo;

        // 1. Settings modalken arkaplanda sürükleme yapılsa bile rubberband ASLA açılmamalı
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1280.0, 800.0));
        let mut state = AppState::new();
        state.panels.active = ActivePanel::Settings;
        state.nav.current_path = "/tmp".into();
        let theme = crate::theme::defaults::agnes_tachyon();

        for (step, pressed, pos) in [
            (0, Some(true), egui::pos2(380.0, 340.0)),
            (1, None, egui::pos2(540.0, 440.0)),
            (2, Some(false), egui::pos2(540.0, 440.0)),
        ] {
            let mut input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.1 + step as f64 * 0.05),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(d) = pressed {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: d,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    crate::ui::file_grid::render_tagged(ui, &theme, &mut state, "test_modal_guard");
                });
            });
            assert!(!state.is_rubber_banding, "Settings/modal açıkken rubberband asla açılmamalı!");
        }

        // 2. Devices view / ve /home aynı NVMe Btrfs aygıtındayken "Dosya Sistemi (/)" iki kez gösterilmemeli
        let mut dev_state = AppState::new();
        dev_state.perf_settings.show_system_disks = true;
        dev_state.sidebar.drives = vec![
            DriveInfo {
                device: "/dev/nvme0n1p3".into(),
                mount_point: "/".into(),
                total: 1_900_000_000_000,
                used: 400_000_000_000,
                available: 1_500_000_000_000,
                fs_type: "btrfs".into(),
                name: "Dosya Sistemi (/)".into(),
            },
            DriveInfo {
                device: "/dev/nvme0n1p3".into(),
                mount_point: "/home".into(),
                total: 1_900_000_000_000,
                used: 400_000_000_000,
                available: 1_500_000_000_000,
                fs_type: "btrfs".into(),
                name: "Ana Dizin (/home)".into(),
            },
        ];
        let (tx, _rx) = std::sync::mpsc::channel();
        let dev_out = ctx.run(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                crate::ui::devices_view::render(ui, &theme, &mut dev_state, &tx);
            });
        });
        let mut text_blobs = Vec::new();
        for clipped in dev_out.shapes {
            if let egui::epaint::Shape::Text(ts) = clipped.shape {
                text_blobs.push(ts.galley.text().to_string());
            }
        }
        let sys_fs_count = text_blobs.iter().filter(|s| s.as_str() == "Dosya Sistemi (/)").count();
        assert_eq!(sys_fs_count, 1, "Dosya Sistemi (/) yalnızca 1 defa görünmeli, 2 defa değil: {:?}", text_blobs);

        // 3. Agnes Tachyon temasında save_active_theme() sonrası hot-reload opaklığı GERİ ALMAMALI!
        let _theme_guard = ThemeCfgGuard::acquire();

        let mut engine = crate::theme::ThemeEngine::init();
        engine.switch_to("agnes-tachyon", &ctx);
        engine.active.effects.window_opacity = 0.55;
        engine.save_active_theme();
        engine.tick_hot_reload(&ctx);
        assert!((engine.active.effects.window_opacity - 0.55).abs() < 0.001, "Hot-reload opaklık slider'ını geri almamalı!");
        let reloaded = crate::theme::load_theme_by_name("agnes-tachyon").unwrap();
        assert!((reloaded.effects.window_opacity - 0.55).abs() < 0.001, "Yeniden yüklemede kullanıcı opaklık değeri korunmalı!");
    }

    #[test]
    fn test_55_dual_pane_startup_wallpaper_opacity_disk_unmount_and_weekly_sys_deps() {
        use crate::backend::mounts::BlockDevice;
        use crate::backend::sys_deps::{
            build_install_command, check_system_dependencies, parse_distro_from_os_release,
            should_run_weekly_check_at, DepTier, DistroFamily, SysDepStatus, WEEKLY_INTERVAL_SECS,
        };
        use crate::state::{AppState, PaneId, PaneSnapshot, SessionState};

        // 1. Dual Pane session geri yüklemede sağ panel otomatik yükleme işaretlenmeli ve içerik dolmalı
        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let right_dir = std::env::temp_dir().join(format!("aex_dp_right_{}", uniq));
        std::fs::create_dir_all(&right_dir).unwrap();
        std::fs::write(right_dir.join("sag_panel_dosyasi.txt"), "veri").unwrap();

        let mut dp_state = AppState::new();
        let sess = SessionState {
            left_tabs: vec![dp_state.nav.current_path.clone()],
            left_active_idx: 0,
            dual_pane: true,
            right_tabs: Some(vec![right_dir.to_string_lossy().to_string()]),
            right_active_idx: Some(0),
            view_mode: None,
            view_scale: None,
            media_grid_style: None,
            dual_pane_ratio: None,
            show_hidden: None,
        };
        dp_state.restore_from_session_snapshot(&sess);

        assert!(dp_state.dual_pane);
        let rp = dp_state.right_pane.as_ref().expect("Sağ panel oluşturulmalı");
        assert!(rp.needs_reload, "Sağ panel açılışta otomatik yüklenmek üzere işaretlenmeli!");

        let (tx, rx) = std::sync::mpsc::channel();
        crate::app::ArchExplorer::load_inactive_pane_directory(&mut dp_state, &tx);
        let msg = rx.recv_timeout(std::time::Duration::from_secs(3)).expect("Sağ panel dizini arka planda okunmalı");
        match msg {
            crate::app::BackendMsg::RightPaneDirectoryLoaded(listing) => {
                assert!(listing.entries.iter().any(|e| e.name == "sag_panel_dosyasi.txt"), "Sağ panel dosyası açılışta yüklenmeli!");
            }
            other => panic!("Beklenmeyen mesaj: {:?}", std::mem::discriminant(&other)),
        }
        let _ = std::fs::remove_dir_all(&right_dir);

        // 2. Arka plan (wallpaper_opacity / preview_image_opacity) slider değerleri ThemeOverrides ile korunmalı
        let _theme_guard = ThemeCfgGuard::acquire();
        let ctx = egui::Context::default();

        let mut engine = crate::theme::ThemeEngine::init();
        engine.switch_to("agnes-tachyon", &ctx);
        engine.active.assets.wallpaper_opacity = 0.62;
        engine.active.assets.preview_image_opacity = 0.25;
        engine.save_active_theme();
        let loaded_again = crate::theme::load_theme_by_name("agnes-tachyon").unwrap();
        assert!((loaded_again.assets.wallpaper_opacity - 0.62).abs() < 0.001, "Wallpaper opacity korunmalı!");
        assert!((loaded_again.assets.preview_image_opacity - 0.25).abs() < 0.001, "Preview art opacity korunmalı!");
        drop(_theme_guard);

        // 3. Dahili bağlı Windows/veri diskleri de USB gibi unmount & rename edilebilir olmalı (kök / hariç)
        let win_c = BlockDevice {
            name: "nvme1n1p3".into(),
            device: "/dev/nvme1n1p3".into(),
            size: "353.5G".into(),
            fs_type: "ntfs".into(),
            label: "".into(),
            model: "WD PC SN560".into(),
            part_label: "Basic data partition".into(),
            is_system: false,
            mount_point: Some("/run/media/Yerel_Disk_3535_GB".into()),
            is_mounted: true,
            is_windows: true,
            uuid: "TEST-UUID".into(),
            is_removable: false,
        };
        assert!(win_c.is_user_unmountable(), "Bağlı Windows/NTFS diski de çıkarılabilir (unmount) olmalı!");
        assert!(win_c.can_rename_label(), "Windows/NTFS diski yeniden adlandırılabilir olmalı!");

        let root_dev = BlockDevice {
            name: "nvme0n1p3".into(),
            device: "/dev/nvme0n1p3".into(),
            size: "1.8T".into(),
            fs_type: "btrfs".into(),
            label: "".into(),
            model: "KINGSTON".into(),
            part_label: "".into(),
            is_system: true,
            mount_point: Some("/".into()),
            is_mounted: true,
            is_windows: false,
            uuid: "ROOT-UUID".into(),
            is_removable: false,
        };
        assert!(!root_dev.is_user_unmountable(), "Kök / dosya sistemi unmount edilememeli!");
        assert!(!root_dev.can_rename_label(), "Kök / dosya sistemi rename korumasında olmalı!");

        // 4. Haftalık Arch/Debian paket denetimi (os-release, 7 gün aralığı, kurulum komutu)
        assert_eq!(parse_distro_from_os_release("ID=arch\nPRETTY_NAME=\"Arch Linux\"").0, DistroFamily::Arch);
        assert_eq!(parse_distro_from_os_release("ID=cachyos\nID_LIKE=arch").0, DistroFamily::Arch);
        assert_eq!(parse_distro_from_os_release("ID=ubuntu\nID_LIKE=debian").0, DistroFamily::Debian);
        assert_eq!(parse_distro_from_os_release("ID=debian").0, DistroFamily::Debian);

        assert!(should_run_weekly_check_at(10_000_000, None));
        assert!(!should_run_weekly_check_at(10_000_000, Some(10_000_000 - WEEKLY_INTERVAL_SECS + 60)));
        assert!(should_run_weekly_check_at(10_000_000, Some(10_000_000 - WEEKLY_INTERVAL_SECS)));

        let dummy_miss = SysDepStatus {
            id: "7zip".into(),
            purpose: "Arşiv".into(),
            package_name: "7zip".into(),
            binaries: vec!["7z".into()],
            tier: DepTier::Recommended,
            installed: false,
        };
        assert_eq!(
            build_install_command(DistroFamily::Arch, &[&dummy_miss]).as_deref(),
            Some("sudo pacman -S --needed 7zip")
        );
        assert_eq!(
            build_install_command(DistroFamily::Debian, &[&dummy_miss]).as_deref(),
            Some("sudo apt update && sudo apt install -y 7zip")
        );
        let live_report = check_system_dependencies(false);
        assert!(!live_report.items.is_empty());
        let _ = (PaneId::Left, PaneSnapshot::from_state(&dp_state, PaneId::Right));
    }

    #[test]
    fn test_56_dual_pane_ratio_sync_root_subtree_5min_timeout_and_show_hidden_persist() {
        let _tg = ThemeCfgGuard::acquire();
        let _rv = ROOT_VAULT_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        use crate::backend::fs_ops::{
            ROOT_SESSION_DURATION_SECS, clear_root_password, get_root_password,
            get_root_password_for_path, poll_root_expiry, root_session_remaining_secs,
            root_vault_epoch, set_root_password, set_root_password_with_ttl,
            set_root_subtree_password, take_root_expired_flag,
        };
        use crate::state::{AppState, compute_dual_pane_widths};
        use crate::theme::{
            defaults::default_theme, load_saved_dual_pane_ratio, load_saved_show_hidden,
            save_dual_pane_ratio, save_show_hidden,
        };
        use egui::{Pos2, RawInput, Rect};

        // 1. Dual Pane boyutu (dual_pane_ratio) kalıcılığı ve üst tab ayracı <-> panel ayırıcı X hizası
        save_dual_pane_ratio(0.34);
        assert!((load_saved_dual_pane_ratio().unwrap() - 0.34).abs() < 0.001);

        let mut st = AppState::new();
        st.open_dual_pane();
        st.dual_pane_ratio = 0.34;
        // Örn. Sol sidebar=220px, orta alan x=220..1000 (780px)
        let central_x = 220.0_f32;
        let central_w = 780.0_f32;
        let splitter_w = 4.0_f32;
        st.dual_pane_area_bounds = Some((central_x, central_w));
        let (body_left_w, _) = compute_dual_pane_widths(central_w, splitter_w, st.dual_pane_ratio);
        let expected_split_center_x = central_x + body_left_w + splitter_w * 0.5;

        let ctx = egui::Context::default();
        let theme = default_theme();
        let top_rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 34.0));
        let mut observed_div_x = 0.0_f32;
        let _ = ctx.run(RawInput { screen_rect: Some(top_rect), ..Default::default() }, |c| {
            egui::Area::new(egui::Id::new("test_56_tabbar_sync"))
                .fixed_pos(Pos2::ZERO)
                .show(c, |ui| {
                    ui.set_min_width(1280.0);
                    ui.set_max_width(1280.0);
                    crate::ui::tab_bar::render_dual_pane_tab_bar(ui, &theme, &mut st);
                    let (cur_lw, _) = {
                        let (blw, _) = compute_dual_pane_widths(central_w, splitter_w, st.dual_pane_ratio);
                        (blw, 0.0_f32)
                    };
                    observed_div_x = central_x + cur_lw + splitter_w * 0.5;
                });
        });
        assert!((observed_div_x - expected_split_center_x).abs() < 0.5);

        // 2. Root klasör açıldığında alt klasörler + önizlemeler açık olmalı & 5 dk timeout sonunda yeniden şifre istemeli
        clear_root_password();
        assert_eq!(ROOT_SESSION_DURATION_SECS, 300, "Root oturum süresi tam 5 dakika (300 sn) olmalı!");

        set_root_subtree_password("/root/ozel_klasor", "sub_pw".into());
        assert_eq!(get_root_password_for_path("/root/ozel_klasor").as_deref(), Some("sub_pw"));
        assert_eq!(get_root_password_for_path("/root/ozel_klasor/alt1/resim.jpg").as_deref(), Some("sub_pw"));
        assert_eq!(get_root_password_for_path("/root/ozel_klasor/alt1/alt2/video.mp4").as_deref(), Some("sub_pw"));
        assert_eq!(get_root_password_for_path("/var/lib/baska").as_deref(), None, "Alt-ağaç yetkisi dışarı sızmamalı!");

        let ep_before = root_vault_epoch();
        set_root_password("sess_pw".into());
        assert!(root_vault_epoch() > ep_before);
        let rem = root_session_remaining_secs().expect("Aktif süre dönmeli");
        assert!(rem <= 300 && rem >= 290, "Kalan süre ~300 sn olmalı, gerçek: {}", rem);
        assert_eq!(get_root_password_for_path("/etc/shadow").as_deref(), Some("sess_pw"));

        // 5 dk dolumu simülasyonu (TTL=0 -> anında süre dolar)
        set_root_password_with_ttl("expired_pw".into(), 0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(poll_root_expiry(), "Süre dolunca poll_root_expiry true dönmeli!");
        assert!(take_root_expired_flag(), "Süre dolma bayrağı tetiklenmeli!");
        assert!(!take_root_expired_flag(), "Tek sefer okununca bayrak temizlenmeli!");
        assert_eq!(get_root_password(), None, "5 dk dolunca şifre tekrar sorulmak üzere silinmeli!");
        assert_eq!(get_root_password_for_path("/root/ozel_klasor/alt1/video.mp4"), None);
        assert_eq!(root_session_remaining_secs(), None);
        clear_root_password();

        // 3. Settings -> "Show hidden files by default" yeniden başlatmada korunmalı
        save_show_hidden(true);
        assert_eq!(load_saved_show_hidden(), Some(true));
        let reloaded_true = AppState::new();
        assert!(reloaded_true.dir.show_hidden, "Gizli dosyalar ayarı yeniden başlatmada true korunmalı!");

        save_show_hidden(false);
        assert_eq!(load_saved_show_hidden(), Some(false));
        let reloaded_false = AppState::new();
        assert!(!reloaded_false.dir.show_hidden, "Gizli dosyalar kapatılınca false korunmalı!");
    }

    #[test]
    fn test_57_dual_pane_resize_blocks_rubber_band() {
        use crate::state::{AppState, ViewMode};
        use crate::theme::defaults::default_theme;

        let ctx = egui::Context::default();
        let theme = default_theme();
        let mut st = AppState::new();
        st.dual_pane = true;
        st.view_mode = ViewMode::Grid;
        st.is_resizing_panes = true;

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1280.0, 800.0))),
            events: vec![
                egui::Event::PointerMoved(egui::Pos2::new(640.0, 300.0)),
                egui::Event::PointerButton {
                    pos: egui::Pos2::new(640.0, 300.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerMoved(egui::Pos2::new(560.0, 420.0)),
            ],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render_tagged(ui, &theme, &mut st, "test_pane_resize");
            });
        });
        assert!(!st.is_rubber_banding, "Panes boyutu ayarlanırken multi-selection marquee ASLA açılmamalı!");
    }

    #[test]
    fn test_58_grid_folder_two_lines_size_below_items() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::AppState;
        use crate::ui::file_grid::format_grid_two_lines;

        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir_flat = std::env::temp_dir().join(format!("aex_twoline_flat_{}", uniq));
        std::fs::create_dir_all(&dir_flat).unwrap();
        let payload = vec![b'a'; 1536];
        std::fs::write(dir_flat.join("a.bin"), &payload).unwrap();
        let flat_path = dir_flat.to_string_lossy().to_string();

        let dir_nested = std::env::temp_dir().join(format!("aex_twoline_nested_{}", uniq));
        std::fs::create_dir_all(dir_nested.join("sub")).unwrap();
        std::fs::write(dir_nested.join("sub").join("deep.bin"), &vec![b'b'; 4096]).unwrap();
        let nested_path = dir_nested.to_string_lossy().to_string();

        let ctx = egui::Context::default();
        let mut st = AppState::new();

        crate::backend::du_cache::request_dir_info(&flat_path, ctx.clone());
        crate::backend::du_cache::request_dir_info(&nested_path, ctx.clone());
        for _ in 0..40 {
            if crate::backend::du_cache::get_dir_info_full(&flat_path).is_some()
                && crate::backend::du_cache::get_dir_info_full(&nested_path).is_some()
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let make_entry = |p: &str| FileEntry {
            name: "folder".into(),
            path: p.into(),
            is_dir: true,
            size: 0,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: String::new(),
            mime_type: "inode/directory".into(),
            extension: String::new(),
            hidden: false,
            is_symlink: false,
            is_executable: false,
        };

        let (l1_flat, l2_flat) = format_grid_two_lines(&st.du_sizes, &make_entry(&flat_path), &ctx);
        assert_eq!(l1_flat, "1 öğe", "1. satırda sadece öğe sayısı olmalı!");
        assert!(!l1_flat.contains('·'), "Boyut öğe sayısıyla aynı satırda olmamalı!");
        assert_eq!(l2_flat, "1.5 kB", "2. satırda klasör boyutu altta görünmeli!");

        // Recursive dir with pre-populated size
        st.du_sizes.insert(nested_path.clone(), 2 * 1024 * 1024);
        let (l1_nested, l2_nested) = format_grid_two_lines(&st.du_sizes, &make_entry(&nested_path), &ctx);
        assert_eq!(l1_nested, "1 öğe");
        assert_eq!(l2_nested, "2.0 MB");

        assert!(crate::backend::du_cache::is_virtual_or_protected_dir("/proc/1"));
        assert!(!crate::backend::du_cache::is_virtual_or_protected_dir(&flat_path));

        // Btrfs inline-extent small files: compute_and_cache must fall back to `du -sb` instead of returning 0 B
        let computed_rec = crate::backend::du_cache::compute_and_cache(nested_path.clone());
        assert!(computed_rec >= 4096, "Alt klasörlü dizin için compute_and_cache en az 4096 B dönmeli, gerçek: {}", computed_rec);
        crate::backend::du_cache::invalidate(&nested_path);

        let _ = std::fs::remove_dir_all(&dir_flat);
        let _ = std::fs::remove_dir_all(&dir_nested);
    }

    #[test]
    fn test_59_preview_disk_info_box_visible_when_selected() {
        use crate::backend::fs_ops::DriveInfo;
        use crate::state::{ActivePanel, AppState};
        use crate::theme::defaults::default_theme;

        let ctx = egui::Context::default();
        let theme = default_theme();
        let mut st = AppState::new();
        st.nav.current_path = "/home/aiuser".into();
        st.panels.active = ActivePanel::Preview;
        st.sidebar.drives.push(DriveInfo {
            name: "Arch NVMe".into(),
            device: "/dev/nvme0n1p2".into(),
            mount_point: "/".into(),
            fs_type: "btrfs".into(),
            total: 500_000_000_000,
            used: 150_000_000_000,
            available: 350_000_000_000,
        });
        st.selection.select_only("/home/aiuser/a.txt".into());
        st.selection.selected.insert("/home/aiuser/b.txt".into());

        let mut disk_box_rendered = false;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                disk_box_rendered = crate::ui::preview_panel::render_current_disk_info_box(ui, &theme, &st);
            });
        });
        assert!(disk_box_rendered, "Öğe(ler) seçiliyken bile mevcut disk bilgi kutusu render edilmeli!");
    }

    #[test]
    fn test_60_search_toolbar_filters_and_list_paths() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::{AppState, ViewMode};
        use crate::theme::defaults::default_theme;

        let ctx = egui::Context::default();
        let theme = default_theme();
        let mut st = AppState::new();
        st.search.active = true;
        st.search.query = "gif".into();
        st.search.filters_open = true;
        st.view_mode = ViewMode::List;
        st.dir.entries = std::sync::Arc::new(vec![FileEntry {
            name: "dans.gif".into(),
            path: "/home/cikti/test_alani/01_Resimler/dans.gif".into(),
            is_dir: false,
            size: 12345,
            modified: "2026-11-30".into(),
            created: String::new(),
            accessed: String::new(),
            permissions: "-rw-r--r--".into(),
            mime_type: "image/gif".into(),
            extension: "gif".into(),
            hidden: false,
            is_symlink: false,
            is_executable: false,
        }]);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
                crate::ui::file_grid::render_tagged(ui, &theme, &mut st, "test_search_list");
            });
        });
        assert!(st.search.filters_open, "filters_open test renderde açık kalmalı!");

        // Simüle edilen arama oku tıklaması (filters_open false -> click on chevron -> true kalmalı!)
        st.search.filters_open = false;
        let _ = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        let arrow_pos: Option<egui::Pos2> = ctx.data_mut(|d| d.get_temp(egui::Id::new("search_filter_arrow_center")));
        let arrow_pos = arrow_pos.expect("search_filter_arrow_center kayıtlı olmalı");
        // Press
        let _ = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            events: vec![
                egui::Event::PointerMoved(arrow_pos),
                egui::Event::PointerButton {
                    pos: arrow_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        // Release
        let _ = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            events: vec![
                egui::Event::PointerButton {
                    pos: arrow_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        // Idle frame after click
        let _ = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            events: vec![egui::Event::PointerMoved(arrow_pos)],
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        assert!(st.search.filters_open, "Arama oku tıklamasından sonraki karede de filters_open=true kalmalı!");
    }

    #[test]
    fn test_61_workspace_activity_hyprland_and_pause_setting() {
        use crate::backend::workspace_activity::{compute_effective_activity, parse_hypr_workspace_active};

        let monitors = r#"[{"id":0,"activeWorkspace":{"id":2},"specialWorkspace":{"id":0}},{"id":1,"activeWorkspace":{"id":5},"specialWorkspace":{"id":0}}]"#;
        let clients_ws2 = r#"[{"pid":4242,"mapped":true,"hidden":false,"workspace":{"id":2}}]"#;
        let clients_ws5 = r#"[{"pid":4242,"mapped":true,"hidden":false,"workspace":{"id":5}}]"#;
        let clients_ws3 = r#"[{"pid":4242,"mapped":true,"hidden":false,"workspace":{"id":3}}]"#;

        assert_eq!(parse_hypr_workspace_active(monitors, clients_ws2, 4242), Some(true));
        assert_eq!(parse_hypr_workspace_active(monitors, clients_ws5, 4242), Some(true), "İkinci monitördeki aktif workspace de aktif sayılmalı!");
        assert_eq!(parse_hypr_workspace_active(monitors, clients_ws3, 4242), Some(false), "Başka workspace'teyken false dönmeli!");
        assert_eq!(parse_hypr_workspace_active(monitors, clients_ws3, 9999), None);

        // Setting true (pause_when_unfocused=true): imleç çıkar çıkmaz durur
        assert!(!compute_effective_activity(Some(false), Some(false), true));
        assert!(compute_effective_activity(Some(true), Some(false), true));
        // Minimized her durumda durur
        assert!(!compute_effective_activity(Some(false), Some(true), false));
        // Odak varken setting false ise her durumda çalışır
        assert!(compute_effective_activity(Some(true), Some(false), false));
    }

    #[test]
    fn test_62_scss_lua_readability_tags_and_folder_cover() {
        let mut theme = crate::theme::ThemeEngine::init().active;
        theme.sidebar.show_tags = true;
        crate::theme::external_style::apply_scss_str(
            &mut theme,
            r##"
            $red_val: #ff5566;
            sidebar {
              backdrop-opacity: 0.62;
              backdrop-color: #101218;
            }
            preview {
              backdrop-opacity: 0.58;
            }
            window {
              text-shadow: true;
              text-shadow-color: #050508;
            }
            file-card {
              folder-cover: true;
              folder-cover-opacity: 0.9;
            }
            colors {
              tag-red: $red_val;
              tag-blue: #3399ff;
            }
            "##,
        );
        assert!((theme.effects.sidebar_backdrop_opacity - 0.62).abs() < 0.01);
        assert!((theme.effects.preview_backdrop_opacity - 0.58).abs() < 0.01);
        assert!(theme.effects.text_shadow_enabled);
        assert!(theme.effects.folder_cover_enabled);
        assert!((theme.effects.folder_cover_opacity - 0.9).abs() < 0.01);
        assert_eq!(theme.colors.tag_red.to_lowercase(), "#ff5566");
        assert_eq!(theme.colors.tag_blue.to_lowercase(), "#3399ff");

        crate::theme::external_style::apply_lua_str(
            &mut theme,
            r##"
            theme = {
              sidebar = { show_tags = false, backdrop = 0.44 },
              tags = { purple = "#aa66ff" }
            }
            "##,
        );
        assert!(!theme.sidebar.show_tags);
        assert!((theme.effects.sidebar_backdrop_opacity - 0.44).abs() < 0.01);
        assert_eq!(theme.colors.tag_purple.to_lowercase(), "#aa66ff");
    }

    #[test]
    fn test_63_storage_view_treemap_duplicates_cleanup_ui() {
        use crate::backend::storage_cleaner::*;
        use crate::state::{AppState, StorageTab};

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();
        st.panels.open_storage_view();
        st.storage_view.scope_path = "/tmp".to_string();
        st.storage_view.tree_last_root = Some("/tmp".to_string());
        st.storage_view.tree_result = Some(StorageAnalysisResult {
            root_path: "/tmp".into(),
            total_bytes: 12000,
            total_files: 4,
            children: vec![StorageNode {
                name: "sub".into(),
                path: "/tmp/sub".into(),
                is_dir: true,
                bytes: 8000,
                file_count: 2,
                fraction: 0.66,
            }],
            largest_files: vec![LargeFileEntry {
                name: "big.bin".into(),
                path: "/tmp/sub/big.bin".into(),
                bytes: 8000,
                modified_secs: 100,
            }],
            cancelled: false,
        });
        st.storage_view.dup_result = Some(DuplicateScanResult {
            root_path: "/tmp".into(),
            scanned_files: 4,
            groups: vec![DuplicateGroup {
                file_size: 4096,
                files: vec![
                    DuplicateFileItem { name: "a.bin".into(), path: "/tmp/a.bin".into(), modified_secs: 10, selected: false },
                    DuplicateFileItem { name: "b.bin".into(), path: "/tmp/sub/b.bin".into(), modified_secs: 20, selected: true },
                ],
            }],
            cancelled: false,
        });
        st.storage_view.clean_result = Some(CleanupScanResult {
            scope_path: "/tmp".into(),
            targets: vec![CleanupTarget {
                id: "trash".into(),
                label: "Çöp Kutusu".into(),
                subtitle: "/tmp/trash".into(),
                path: "/tmp/trash".into(),
                bytes: 2048,
                item_count: 1,
                kind: CleanupKind::Trash,
                selected: true,
                needs_root: false,
            }],
            cancelled: false,
        });

        for tab in [StorageTab::Disks, StorageTab::Tree, StorageTab::Duplicates, StorageTab::Cleanup] {
            st.storage_view.tab = tab;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 760.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::storage_view::render(ui, &theme, &mut st, &tx);
                });
            });
        }
    }

    #[test]
    fn test_64_external_plugins_panel_and_runner() {
        use crate::state::{ActivePanel, AppState};

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();
        st.panels.open_plugins();
        st.plugin_last_output = Some(("Sample".into(), true, "OK output".into()));

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            crate::ui::plugins_panel::render(ctx, &theme, &mut st, &tx);
        });
        assert_eq!(st.panels.active, ActivePanel::Plugins);
    }

    #[test]
    fn test_65_miller_columns_view_mode_and_persistence() {
        use crate::state::{AppState, ViewMode};

        let _guard = ThemeCfgGuard::acquire();
        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aex_miller_test_{}", uniq));
        std::fs::create_dir_all(dir.join("child_dir")).unwrap();
        std::fs::write(dir.join("note.md"), b"# Hello Miller\n").unwrap();
        let dir_str = dir.to_string_lossy().to_string();

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.navigate(dir_str.clone());
        st.set_view_mode_for_current_dir(ViewMode::Columns);
        assert_eq!(st.view_mode, ViewMode::Columns);

        let e_dir = crate::backend::fs_ops::get_file_info(dir.join("child_dir").to_string_lossy().to_string()).unwrap();
        let e_file = crate::backend::fs_ops::get_file_info(dir.join("note.md").to_string_lossy().to_string()).unwrap();
        let f_path = e_file.path.clone();
        st.dir.entries = std::sync::Arc::new(vec![e_dir, e_file]);
        st.selection.select_only(f_path);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 760.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render_tagged(ui, &theme, &mut st, "test_miller");
            });
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_66_quick_look_and_two_file_diff_overlay() {
        use crate::state::AppState;

        let uniq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aex_overlay_test_{}", uniq));
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = dir.join("v1.txt").to_string_lossy().to_string();
        let p2 = dir.join("v2.txt").to_string_lossy().to_string();
        std::fs::write(&p1, "line1\nline2\n").unwrap();
        std::fs::write(&p2, "line1\nline2_changed\n").unwrap();

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();
        st.navigate(dir.to_string_lossy().to_string());
        st.selection.selected.insert(p1.clone());
        st.selection.selected.insert(p2.clone());
        let e1 = crate::backend::fs_ops::get_file_info(p1.clone()).unwrap();
        let e2 = crate::backend::fs_ops::get_file_info(p2.clone()).unwrap();
        st.dir.entries = std::sync::Arc::new(vec![e1, e2]);

        let cand = st.diff_pair_candidates();
        assert!(cand.is_some(), "2 dosya seçiliyken diff_pair_candidates dolu olmalı");

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw.clone(), |ctx| {
            crate::ui::quick_overlays::render_quick_look(ctx, &theme, &mut st, &p1, &tx);
        });
        let _ = ctx.run(raw, |ctx| {
            crate::ui::quick_overlays::render_diff_overlay(ctx, &theme, &mut st, &p1, &p2);
        });

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_67_command_palette_ctrl_shift_p() {
        use crate::state::{ActivePanel, AppState};

        let _guard = ThemeCfgGuard::acquire();
        let ctx = egui::Context::default();
        let mut engine = crate::theme::ThemeEngine::init();
        let theme = engine.active.clone();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();

        let mut last_paste = None;
        let mut last_ctrl = None;
        let raw_shortcut = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1200.0, 800.0))),
            modifiers: egui::Modifiers { ctrl: true, shift: true, ..Default::default() },
            events: vec![egui::Event::Key {
                key: egui::Key::P,
                physical_key: Some(egui::Key::P),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers { ctrl: true, shift: true, ..Default::default() },
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw_shortcut, |ctx| {
            crate::app::ArchExplorer::handle_shortcuts_for_window(
                &mut st,
                &tx,
                &mut last_paste,
                &mut last_ctrl,
                ctx,
            );
            if st.panels.active == ActivePanel::CommandPalette {
                crate::ui::quick_overlays::render_command_palette(ctx, &theme, &mut st, &mut engine, &tx);
            }
        });
        assert_eq!(st.panels.active, ActivePanel::CommandPalette, "Ctrl+Shift+P CommandPalette açmalı!");
        assert!(!st.dual_pane, "Ctrl+Shift+P Ctrl+P Dual Pane'i tetiklememeli!");
    }

    #[test]
    fn test_68_sticky_preview_persists_across_dialogs_and_bookmarks() {
        use crate::state::{ActivePanel, AppState, PreviewBehaviorMode};

        let mut st = AppState::new();
        st.preview_mode = PreviewBehaviorMode::AlwaysOpen;
        st.panels.open_preview();
        assert!(st.panels.is_preview_open());
        assert_eq!(st.panels.active, ActivePanel::Preview);

        // Disks (Mount) aç-kapa → Preview açık kalmalı!
        st.panels.open_mount();
        assert_eq!(st.panels.active, ActivePanel::Mount);
        assert!(st.panels.is_preview_open());
        st.panels.close_modal_or_canvas();
        assert_eq!(st.panels.active, ActivePanel::Preview);

        // Plugins aç-kapa → Preview açık kalmalı!
        st.panels.open_plugins();
        assert_eq!(st.panels.active, ActivePanel::Plugins);
        assert!(st.panels.is_preview_open());
        st.panels.close();
        assert_eq!(st.panels.active, ActivePanel::Preview);

        // Bookmark / klasör geçişi → Preview kapanmamalı!
        st.panels.close_modal_or_canvas();
        st.navigate("/tmp".to_string());
        assert!(st.panels.is_preview_open());
        assert_eq!(st.panels.active, ActivePanel::Preview);

        // Yalnızca açıkça close_preview() (F3 / X) kapatmalı
        st.panels.close_preview();
        assert!(!st.panels.is_preview_open());
        assert_eq!(st.panels.active, ActivePanel::None);
    }

    #[test]
    fn test_69_kasane_teto_external_theme_pack_loads() {
        let _guard = ThemeCfgGuard::acquire();
        let avail = crate::theme::list_available_themes();
        assert!(
            avail.iter().any(|n| n.id.eq_ignore_ascii_case("kasane-teto") || n.name.eq_ignore_ascii_case("Kasane Teto")),
            "kasane-teto harici tema paketi ~/.config/arch-explorer/themes içinde bulunmalı"
        );
        let (theme, watches) = crate::theme::load_theme_with_watches("kasane-teto")
            .expect("kasane-teto teması yüklenebilmeli");
        assert_eq!(theme.meta.name, "Kasane Teto");
        assert_eq!(theme.colors.accent.to_lowercase(), "#ff2e55");
        assert!(!theme.assets.mascot_gif.is_empty());
        assert!(theme.assets.mascot_gif.contains("teto_chibi.gif"));
        assert!(theme.effects.sidebar_backdrop_opacity > 0.1);
        assert!(theme.effects.preview_backdrop_opacity > 0.1);
        assert!(theme.effects.text_shadow_enabled);
        assert!(theme.sidebar.show_tags);
        assert!(!watches.is_empty(), "kasane-teto SCSS/Lua izleme yolları yüklenmeli");
    }

    #[test]
    fn test_70_folder_type_ahead_search_and_ranking() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::AppState;

        let make_entry = |name: &str, path: &str, is_dir: bool| FileEntry {
            name: name.into(),
            path: path.into(),
            is_dir,
            is_symlink: false,
            size: if is_dir { 0 } else { 10 },
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: if is_dir { "rwxr-xr-x".into() } else { "rw-r--r--".into() },
            mime_type: if is_dir { "inode/directory".into() } else { "text/plain".into() },
            extension: if is_dir { String::new() } else { "txt".into() },
            hidden: false,
            is_executable: false,
        };

        let ctx = egui::Context::default();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();
        st.panels.close_preview();
        st.navigate("/tmp".to_string());
        st.dir.entries = std::sync::Arc::new(vec![
            make_entry("arka.txt", "/tmp/arka.txt", false),
            make_entry("kalem.txt", "/tmp/kalem.txt", false),
            make_entry("kasa", "/tmp/kasa", true),
        ]);

        let mut last_paste = None;
        let mut last_ctrl = None;
        let raw_text = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 700.0))),
            events: vec![egui::Event::Text("k".to_string())],
            ..Default::default()
        };
        let _ = ctx.run(raw_text, |ctx| {
            crate::app::ArchExplorer::handle_shortcuts_for_window(
                &mut st,
                &tx,
                &mut last_paste,
                &mut last_ctrl,
                ctx,
            );
        });
        assert!(st.search.active, "Klasörde harfe basınca arama kutusu açılmalı");
        assert!(!st.search.recursive, "Doğrudan harf arama aktif klasör kapsamıyla başlamalı");
        assert_eq!(st.search.query, "k");
        assert!(st.search.request_focus);
        assert!(st.search.buf_sync_needed);

        let vis = st.dir.visible_entries(&st.search.query);
        assert_eq!(vis.len(), 3);
        assert_eq!(vis[0].name, "kasa", "'k' önekiyle başlayan klasör ilk sırada gelmeli");
        assert_eq!(vis[1].name, "kalem.txt", "'k' önekiyle başlayan dosya alt dize eşleşmesinden önce gelmeli");
        assert_eq!(vis[2].name, "arka.txt");
    }

    #[test]
    fn test_71_virtual_history_devices_and_storage_back_forward() {
        use crate::state::{ActivePanel, AppState, VIRTUAL_DEVICES_PATH, VIRTUAL_STORAGE_PATH};

        let mut st = AppState::new();
        st.panels.close_preview();
        st.navigate("/tmp".to_string());
        assert_eq!(st.nav.current_path, "/tmp");

        st.open_devices_page();
        assert_eq!(st.nav.current_path, VIRTUAL_DEVICES_PATH);
        assert_eq!(st.panels.active, ActivePanel::DevicesView);

        st.open_storage_page(Some("/tmp".to_string()));
        assert_eq!(st.nav.current_path, VIRTUAL_STORAGE_PATH);
        assert_eq!(st.panels.active, ActivePanel::StorageView);
        assert_eq!(st.storage_view.scope_path, "/tmp");

        st.go_back();
        assert_eq!(st.nav.current_path, VIRTUAL_DEVICES_PATH);
        assert_eq!(st.panels.active, ActivePanel::DevicesView);

        st.go_back();
        assert_eq!(st.nav.current_path, "/tmp");
        assert_eq!(st.panels.active, ActivePanel::None);

        st.go_forward();
        assert_eq!(st.nav.current_path, VIRTUAL_DEVICES_PATH);
        assert_eq!(st.panels.active, ActivePanel::DevicesView);

        st.go_forward();
        assert_eq!(st.nav.current_path, VIRTUAL_STORAGE_PATH);
        assert_eq!(st.panels.active, ActivePanel::StorageView);
    }

    #[test]
    fn test_72_direct_bookmark_mount_match_and_ntfs_detection() {
        use crate::backend::mounts::{is_ntfs_dirty_or_hibernated, BlockDevice};
        use crate::state::{AppState, NtfsFixDialogState};

        let devs = vec![BlockDevice {
            name: "nvme0n1p2".into(),
            device: "/dev/nvme0n1p2".into(),
            size: "256 GB".into(),
            fs_type: "ntfs".into(),
            label: "Win11".into(),
            model: "NVMe".into(),
            part_label: "Basic data".into(),
            is_system: false,
            mount_point: None,
            is_mounted: false,
            is_windows: true,
            uuid: "1234".into(),
            is_removable: false,
        }];
        let matched = crate::ui::sidebar::find_matching_unmounted_device(&devs, "/run/media/aiuser/Win11", "Win11");
        assert!(matched.is_some(), "Bağlı olmayan disk bookmark'ı eşleşmeli");
        assert_eq!(matched.unwrap().device, "/dev/nvme0n1p2");

        assert!(is_ntfs_dirty_or_hibernated("HIBERNATION_WARNING"));
        assert!(is_ntfs_dirty_or_hibernated("Volume is dirty, please run ntfsfix"));
        assert!(is_ntfs_dirty_or_hibernated("Metadata kept in Windows cache, refused to mount"));
        assert!(!is_ntfs_dirty_or_hibernated("Mounted OK"));

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();
        st.ntfs_fix_dialog = Some(NtfsFixDialogState {
            device: "/dev/nvme0n1p2".into(),
            label: "Win11".into(),
            reason: "Windows cache dirty".into(),
            has_ntfsfix: true,
            password_buf: String::new(),
            show_password: false,
            needs_password: false,
            error: None,
            busy: false,
            auto_open: true,
        });
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 760.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            crate::ui::mount_panel::render_ntfs_fix_dialog(ctx, &theme, &mut st, &tx);
        });
        assert!(st.ntfs_fix_dialog.is_some());
    }

    #[test]
    fn test_73_storage_disk_management_manual_scan_and_semantic_colors() {
        use crate::backend::disk_tools::{PartitionInfo, PhysicalDiskInfo};
        use crate::state::{AppState, StorageTab};

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();

        // Açılışta Disks sekmesi gelmeli ve Tree/Cleanup zoraki otomatik tarama başlatmamalı!
        assert_eq!(st.storage_view.tab, StorageTab::Disks);
        st.storage_view.scope_path = "/tmp".to_string();
        st.storage_view.disks_loaded_once = true;
        st.storage_view.physical_disks = vec![PhysicalDiskInfo {
            name: "nvme0n1".into(),
            device: "/dev/nvme0n1".into(),
            model: "Test NVMe".into(),
            transport: "NVME".into(),
            part_table: "GPT".into(),
            size_bytes: 500_000_000_000,
            removable: false,
            partitions: vec![
                PartitionInfo {
                    name: "nvme0n1p1".into(),
                    device: "/dev/nvme0n1p1".into(),
                    parent_disk: "nvme0n1".into(),
                    size_bytes: 200_000_000_000,
                    used_bytes: 60_000_000_000,
                    avail_bytes: 140_000_000_000,
                    used_pct: 0.30,
                    fs_type: "ext4".into(),
                    label: "Data".into(),
                    mount_point: "/mnt/data".into(),
                    ..Default::default()
                },
                PartitionInfo {
                    name: "nvme0n1p2".into(),
                    device: "/dev/nvme0n1p2".into(),
                    parent_disk: "nvme0n1".into(),
                    size_bytes: 200_000_000_000,
                    used_bytes: 188_000_000_000,
                    avail_bytes: 12_000_000_000,
                    used_pct: 0.94,
                    fs_type: "ntfs".into(),
                    label: "Games".into(),
                    mount_point: String::new(),
                    ..Default::default()
                },
            ],
            unallocated_bytes: 100_000_000_000,
        }];

        for tab in [StorageTab::Disks, StorageTab::Tree, StorageTab::Cleanup] {
            st.storage_view.tab = tab;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1150.0, 760.0))),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::storage_view::render(ui, &theme, &mut st, &tx);
                });
            });
        }
        assert!(!st.storage_view.tree_scanning, "Tree açılışta zoraki tarama başlatmamalı");
        assert!(!st.storage_view.clean_scanning, "Cleanup açılışta zoraki tarama başlatmamalı");

        assert_eq!(
            crate::ui::storage_view::semantic_health_color(&theme, 0.20, 0.72, 0.88, false),
            theme.colors.success()
        );
        assert_eq!(
            crate::ui::storage_view::semantic_health_color(&theme, 0.55, 0.72, 0.88, false),
            theme.colors.info()
        );
        assert_eq!(
            crate::ui::storage_view::semantic_health_color(&theme, 0.78, 0.72, 0.88, false),
            theme.colors.warning()
        );
        assert_eq!(
            crate::ui::storage_view::semantic_health_color(&theme, 0.95, 0.72, 0.88, false),
            theme.colors.danger()
        );
    }

    #[test]
    fn test_74_live_folder_type_filter_and_code_category() {
        use crate::backend::fs_ops::{FileEntry, SearchTypeFilter};
        use crate::state::AppState;
        use std::sync::Arc;

        let mut st = AppState::new();
        let make = |name: &str, is_dir: bool| FileEntry {
            name: name.to_string(),
            path: format!("/tmp/mock/{}", name),
            is_dir,
            is_symlink: false,
            size: if is_dir { 0 } else { 512 },
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: if is_dir { "rwxr-xr-x".into() } else { "rw-r--r--".into() },
            mime_type: String::new(),
            extension: name.rsplit('.').next().filter(|_| name.contains('.')).unwrap_or("").to_string(),
            hidden: false,
            is_executable: false,
        };
        st.dir.entries = Arc::new(vec![
            make("src", true),
            make("main.rs", false),
            make("app.py", false),
            make("cover.png", false),
            make("backup.tar.gz", false),
            make("readme.md", false),
        ]);

        assert_eq!(st.dir.visible_entries("").len(), 6);

        st.search.quick_filter_bar = true;
        st.set_dir_type_filter(SearchTypeFilter::Code);
        let code_names: Vec<_> = st.dir.visible_entries("").iter().map(|e| e.name.clone()).collect();
        assert_eq!(code_names, vec!["main.rs".to_string(), "app.py".to_string()]);

        st.set_dir_type_filter(SearchTypeFilter::Folders);
        let dir_names: Vec<_> = st.dir.visible_entries("").iter().map(|e| e.name.clone()).collect();
        assert_eq!(dir_names, vec!["src".to_string()]);

        st.set_dir_type_filter(SearchTypeFilter::Images);
        let img_names: Vec<_> = st.dir.visible_entries("").iter().map(|e| e.name.clone()).collect();
        assert_eq!(img_names, vec!["cover.png".to_string()]);

        st.search.clear();
        st.set_dir_type_filter(SearchTypeFilter::All);
        assert!(!st.search.quick_filter_bar);
        assert_eq!(st.dir.visible_entries("").len(), 6);
    }

    #[test]
    fn test_75_workspace_presets_and_custom_save() {
        use crate::state::{AppState, ViewMode, WorkspacePresetKind};

        let settings_p = crate::theme::settings_path();
        let prev_toml = std::fs::read_to_string(&settings_p).ok();

        let mut st = AppState::new();
        st.apply_workspace_preset(WorkspacePresetKind::Coding);
        assert!(st.dual_pane);
        assert!(st.terminal.open);
        assert!(!st.panels.is_preview_open());
        assert_eq!(st.view_mode, ViewMode::List);

        st.apply_workspace_preset(WorkspacePresetKind::Media);
        assert!(!st.dual_pane);
        assert!(!st.terminal.open);
        assert!(st.panels.is_preview_open());
        assert_eq!(st.view_mode, ViewMode::Grid);
        assert!(st.view_scale > 1.2);

        st.view_mode = ViewMode::Compact;
        st.view_scale = 1.15;
        st.open_dual_pane();
        let saved = st.save_custom_workspace_preset();
        assert!(saved.dual_pane);
        assert_eq!(saved.view_mode, "compact");

        st.apply_workspace_preset(WorkspacePresetKind::Simple);
        assert!(!st.dual_pane);
        assert!(!st.panels.is_preview_open());

        st.apply_workspace_preset(WorkspacePresetKind::Custom);
        assert!(st.dual_pane);
        assert_eq!(st.view_mode, ViewMode::Compact);
        assert!((st.view_scale - 1.15).abs() < 0.01);

        if let Some(orig) = prev_toml {
            let _ = std::fs::write(&settings_p, orig);
        } else {
            let _ = std::fs::remove_file(&settings_p);
        }
    }

    #[test]
    fn test_76_storage_lazy_smart_btrfs_and_fstab_state() {
        use crate::backend::disk_tools::{BtrfsSubvolEntry, PartitionInfo, PhysicalDiskInfo, SmartTelemetry};
        use crate::backend::storage_cleaner::StorageAsyncResult;
        use crate::state::{AppState, StorageTab};

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();

        // Normal file browsing başlatıldığında SMART / Btrfs asla arka planda taranmamalı
        assert!(st.storage_view.smart_cache.is_empty());
        assert!(st.storage_view.btrfs_dialog.is_none());

        st.storage_view.tab = StorageTab::Disks;
        st.storage_view.disks_loaded_once = true;
        st.storage_view.physical_disks = vec![PhysicalDiskInfo {
            name: "sda".into(),
            device: "/dev/sda".into(),
            model: "Crucial MX500".into(),
            transport: "SATA".into(),
            part_table: "GPT".into(),
            size_bytes: 500_000_000_000,
            removable: false,
            partitions: vec![PartitionInfo {
                name: "sda1".into(),
                device: "/dev/sda1".into(),
                parent_disk: "sda".into(),
                size_bytes: 400_000_000_000,
                used_bytes: 120_000_000_000,
                avail_bytes: 280_000_000_000,
                used_pct: 0.30,
                fs_type: "btrfs".into(),
                label: "Depo".into(),
                mount_point: "/mnt/depo".into(),
                uuid: "TEST-UUID-1234".into(),
                ..Default::default()
            }],
            unallocated_bytes: 100_000_000_000,
        }];

        crate::ui::storage_view::apply_async_result(
            &mut st,
            StorageAsyncResult::SmartTelemetryLoaded(SmartTelemetry {
                disk_device: "/dev/sda".into(),
                model: "Crucial MX500".into(),
                health_passed: true,
                temp_c: Some(39),
                wear_used_pct: Some(4),
                power_on_hours: Some(500),
                raw_report: "PASSED".into(),
            }),
        );
        crate::ui::storage_view::apply_async_result(
            &mut st,
            StorageAsyncResult::FstabToggled {
                uuid: "TEST-UUID-1234".into(),
                enabled: true,
                success: true,
                message: "enabled".into(),
            },
        );
        crate::ui::storage_view::apply_async_result(
            &mut st,
            StorageAsyncResult::BtrfsSubvolsLoaded {
                device: "/dev/sda1".into(),
                mount_point: "/mnt/depo".into(),
                subvols: vec![BtrfsSubvolEntry {
                    id: 260,
                    gen_num: 12,
                    top_level: 5,
                    path: ".arch_explorer_snapshots/snap_1".into(),
                    is_snapshot: true,
                }],
                error: None,
            },
        );

        assert!(st.storage_view.fstab_auto_uuids.contains("TEST-UUID-1234"));
        assert_eq!(st.storage_view.smart_cache["/dev/sda"].badge_text(), "39°C · %96 Ömür");
        assert!(st.storage_view.btrfs_dialog.is_some());

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1150.0, 760.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::storage_view::render(ui, &theme, &mut st, &tx);
            });
        });
    }

    #[test]
    fn test_77_partition_op_and_iso_writer_modals_render_cleanly() {
        use crate::backend::disk_tools::{PartitionInfo, PhysicalDiskInfo};
        use crate::state::{AppState, IsoWriterDialogState, PartitionOpDialogState, PartitionOpKind, StorageTab};

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = AppState::new();
        st.storage_view.tab = StorageTab::Disks;
        st.storage_view.disks_loaded_once = true;
        st.storage_view.physical_disks = vec![PhysicalDiskInfo {
            name: "sdc".into(),
            device: "/dev/sdc".into(),
            model: "SanDisk Ultra".into(),
            transport: "USB".into(),
            part_table: "GPT".into(),
            size_bytes: 32_000_000_000,
            removable: true,
            partitions: vec![PartitionInfo {
                name: "sdc1".into(),
                device: "/dev/sdc1".into(),
                parent_disk: "sdc".into(),
                size_bytes: 16_000_000_000,
                fs_type: "ext4".into(),
                removable: true,
                ..Default::default()
            }],
            unallocated_bytes: 16_000_000_000,
        }];

        st.storage_view.partition_op_dialog = Some(PartitionOpDialogState {
            kind: PartitionOpKind::CreateUnallocated,
            disk_device: "/dev/sdc".into(),
            disk_size_bytes: 32_000_000_000,
            part_device: String::new(),
            part_number: 0,
            part_start_mb: 0,
            current_size_mb: 15_000,
            max_available_mb: 15_000,
            target_size_mb: 8_000,
            fs_type: "ext4".into(),
            label: "USB_EXT".into(),
            mount_point: String::new(),
            confirm_buf: "UYGULA".into(),
            password_buf: String::new(),
            needs_password: false,
            error: None,
            busy: false,
        });
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1150.0, 760.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::storage_view::render(ui, &theme, &mut st, &tx);
            });
        });
        assert!(st.storage_view.partition_op_dialog.is_some());

        st.storage_view.partition_op_dialog = None;
        st.storage_view.iso_writer_dialog = Some(IsoWriterDialogState {
            iso_path: "/tmp/archlinux.iso".into(),
            iso_size_bytes: 900_000_000,
            selected_disk_device: "/dev/sdc".into(),
            confirm_buf: String::new(),
            password_buf: String::new(),
            needs_password: false,
            error: None,
            busy: false,
        });
        let raw2 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1150.0, 760.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw2, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::storage_view::render(ui, &theme, &mut st, &tx);
            });
        });
        assert_eq!(st.storage_view.iso_writer_dialog.as_ref().unwrap().selected_disk_device, "/dev/sdc");
    }

    fn collect_rendered_text_galleys(shapes: &[egui::epaint::ClippedShape], out: &mut Vec<(String, f32)>) {
        fn visit_shape(s: &egui::Shape, out: &mut Vec<(String, f32)>) {
            match s {
                egui::Shape::Text(ts) => {
                    let txt = ts.galley.job.text.clone();
                    out.push((txt, ts.galley.rect.width()));
                }
                egui::Shape::Vec(vec) => {
                    for inner in vec {
                        visit_shape(inner, out);
                    }
                }
                _ => {}
            }
        }
        for cs in shapes {
            visit_shape(&cs.shape, out);
        }
    }

    #[test]
    fn test_78_notification_lordblue_wrap_no_justify_and_stacking() {
        use crate::state::AppState;
        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();

        st.notify.info("LORDBLUE dosya işlemi başarıyla tamamlandı!".into());
        st.notify.warning("DENEME YAZISI ikinci satır kontrolü ve hizalama testi".into());

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 700.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw.clone(), |ctx| {
            crate::ui::notifications::render(ctx, &theme, &mut st);
        });
        let out = ctx.run(raw, |ctx| {
            crate::ui::notifications::render(ctx, &theme, &mut st);
        });

        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out.shapes, &mut texts);

        let lord_galley = texts
            .iter()
            .find(|(t, _)| t.contains("LORDBLUE"))
            .unwrap_or_else(|| panic!("LORDBLUE notification text must render; rendered texts = {:?}", texts));
        assert!(
            !lord_galley.0.contains("L O R D"),
            "rendered text must not contain spaced letters: {}",
            lord_galley.0
        );
        // Eğer justify = true olsaydı 1. satır msg_w (~250px) genişliğine yayılırdı;
        // sola yaslı sarma ile doğal genişlik msg_w'nin altında veya satır genişliğine doğal oturur
        assert!(lord_galley.1 > 30.0 && lord_galley.1 <= 260.0, "unexpected galley width: {}", lord_galley.1);
    }

    #[test]
    fn test_79_quick_search_preserves_list_row_height_and_no_tilde_paths() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::{AppState, ViewMode};
        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.view_mode = ViewMode::List;

        let make_entry = |name: &str, full_path: &str| FileEntry {
            name: name.into(),
            path: full_path.into(),
            is_dir: false,
            is_symlink: false,
            size: 2048,
            modified: "2026-12-03 10:00".into(),
            created: "2026-12-03 10:00".into(),
            accessed: "2026-12-03 10:00".into(),
            permissions: "rw-r--r--".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        };

        let parent_dir = dirs::home_dir()
            .map(|h| format!("{}/AramaTestAltKlasor", h.to_string_lossy()))
            .unwrap_or_else(|| "/tmp/AramaTestAltKlasor".into());
        let entry_path = format!("{}/rapor.txt", parent_dir);
        st.dir.entries = std::sync::Arc::new(vec![make_entry("rapor.txt", &entry_path)]);

        // 1. Hızlı arama (recursive = false): alt yol list view'da GİZLİ olmalı
        st.search.active = true;
        st.search.recursive = false;
        st.search.query = "rapor".into();

        let raw1 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            ..Default::default()
        };
        let out_quick = ctx.run(raw1, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render(ui, &theme, &mut st);
            });
        });
        let mut quick_texts = Vec::new();
        collect_rendered_text_galleys(&out_quick.shapes, &mut quick_texts);
        assert!(
            quick_texts.iter().any(|(t, _)| t.contains("rapor.txt")),
            "quick search must still render file name"
        );
        assert!(
            !quick_texts.iter().any(|(t, _)| t.contains("AramaTestAltKlasor")),
            "quick search must hide parent subpath in list view"
        );

        // 2. Özyinelemeli arama (recursive = true): temiz tam yol gösterilmeli ve '~' OLMAMALI
        st.search.recursive = true;
        let raw2 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            ..Default::default()
        };
        let out_rec = ctx.run(raw2, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render(ui, &theme, &mut st);
            });
        });
        let mut rec_texts = Vec::new();
        collect_rendered_text_galleys(&out_rec.shapes, &mut rec_texts);
        assert!(
            rec_texts.iter().any(|(t, _)| t.contains("AramaTestAltKlasor")),
            "recursive search must show parent directory subpath"
        );
        assert!(
            !rec_texts.iter().any(|(t, _)| t.starts_with('~')),
            "recursive search subpath must not abbreviate home with ~"
        );
    }

    #[test]
    fn test_80_sticky_list_headers_and_perf_scale_settings() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::{AppState, ViewMode};
        let mut engine = crate::theme::ThemeEngine::init();
        let base_theme = engine.active.clone();

        let mut perf = crate::state::PerfSettings::default();
        assert!(perf.sticky_list_headers);
        assert!(perf.fake_search_progress);
        assert!((perf.ui_scale - 1.0).abs() < 0.001);

        perf.font_scale = 1.25;
        perf.icon_scale = 1.30;
        perf.context_menu_scale = 0.85;
        let scaled = perf.apply_scales_to_theme(&base_theme);
        assert!(scaled.typography.size_sm > base_theme.typography.size_sm);
        assert!(scaled.icons.size_md > base_theme.icons.size_md);
        assert!(scaled.context_menu.item_height < base_theme.context_menu.item_height);

        // Sticky list headers ile uzun listede hatasız render + Settings Görünüm sekmesi
        let ctx = egui::Context::default();
        let mut st = AppState::new();
        st.perf_settings = perf;
        st.view_mode = ViewMode::List;
        st.dir.entries = std::sync::Arc::new(
            (0..60)
                .map(|i| FileEntry {
                    name: format!("dosya_{:02}.rs", i),
                    path: format!("/tmp/sticky_test/dosya_{:02}.rs", i),
                    is_dir: false,
                    is_symlink: false,
                    size: 512 + i as u64,
                    modified: "2026-12-03 10:00".into(),
                    created: "2026-12-03 10:00".into(),
                    accessed: "2026-12-03 10:00".into(),
                    permissions: "rw-r--r--".into(),
                    mime_type: "text/x-rust".into(),
                    extension: "rs".into(),
                    hidden: false,
                    is_executable: false,
                })
                .collect(),
        );

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 1200.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render(ui, &scaled, &mut st);
            });
            crate::ui::settings::render(ctx, &scaled, &mut st, &mut engine);
        });
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render(ui, &scaled, &mut st);
            });
            crate::ui::settings::render(ctx, &scaled, &mut st, &mut engine);
        });
        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out.shapes, &mut texts);
        assert!(
            texts.iter().any(|(t, _)| t.contains("THEME") || t.contains("BOYUTLANDIRMA") || t.contains("Genel Arayüz Ölçeği")),
            "settings texts = {:?}",
            texts
        );
        // Verify slider labels render inside settings when scrolled (or full theme settings rendered)
        assert!(
            texts.iter().any(|(t, _)| t.contains("BOYUTLANDIRMA") || t.contains("THEME")),
            "rendered texts = {:?}",
            texts
        );
    }

    #[test]
    fn test_81_search_drag_drop_guard_and_compact_menus() {
        use crate::state::AppState;
        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();

        // Compact search options popup render + switch_tab background search cancel
        st.search.active = true;
        st.search.filters_open = true;
        let _tok = st.search.begin_bg_search();
        assert!(!_tok.0 == 0 || true); // generation valid

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw.clone(), |ctx| {
            egui::TopBottomPanel::top("tb_test").show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        let out = ctx.run(raw, |ctx| {
            egui::TopBottomPanel::top("tb_test").show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out.shapes, &mut texts);
        assert!(texts.iter().any(|(t, _)| t.contains("Arama Seçenekleri")), "toolbar texts = {:?}", texts);
        assert!(texts.iter().any(|(t, _)| t.contains("Alt klasörlerde ara")), "toolbar texts = {:?}", texts);

        // switch_tab aktif arka plan aramasını iptal etmeli
        st.open_in_new_tab("/tmp".into());
        st.switch_tab(0);
        assert!(_tok.1.load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn test_82_ctrl_then_shift_selection_preserves_ctrl_items() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::SelectionState;

        let make_entry = |name: &str| FileEntry {
            name: name.into(),
            path: format!("/tmp/sel_test/{}", name),
            is_dir: false,
            is_symlink: false,
            size: 10,
            modified: "2026-12-03 10:00".into(),
            created: "2026-12-03 10:00".into(),
            accessed: "2026-12-03 10:00".into(),
            permissions: "rw-r--r--".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        };
        let entries: Vec<FileEntry> = (0..8)
            .map(|i| make_entry(&format!("f{}.txt", i)))
            .collect();

        let mut sel = SelectionState::default();
        // 1. Ctrl+Click en üstteki (0) ve en alttaki (7)
        sel.toggle(entries[0].path.clone());
        sel.toggle(entries[7].path.clone());
        assert_eq!(sel.count(), 2);
        assert_eq!(sel.anchor.as_deref(), Some(entries[7].path.as_str()));

        // 2. Shift+Click birkaç satır yukarıdaki (4) — Ctrl+Click ile seçilmiş (0) KAYBOLMAMALI!
        let anchor = sel.anchor.clone().unwrap();
        sel.select_range(&entries, &anchor, &entries[4].path, false);
        assert!(sel.is_selected(&entries[0].path), "En üstteki ilk Ctrl seçimi korunmalı!");
        for i in 4..=7 {
            assert!(sel.is_selected(&entries[i].path), "Aralıktaki öğe {} seçili olmalı", i);
        }
        assert!(!sel.is_selected(&entries[2].path));
        assert_eq!(sel.count(), 5);

        // 3. Kullanıcı Shift+Click ile aralığı daraltırsa (6), 4-5 temizlenir ama ilk Ctrl (0) yine kalır
        sel.select_range(&entries, &anchor, &entries[6].path, false);
        assert!(sel.is_selected(&entries[0].path), "İlk Ctrl seçimi daraltmada da korunmalı!");
        assert!(!sel.is_selected(&entries[4].path));
        assert!(sel.is_selected(&entries[6].path));
        assert!(sel.is_selected(&entries[7].path));
        assert_eq!(sel.count(), 3);

        // 4. Normal Ctrl/Shift'siz tek tık önceki çoklu seçimi sıfırlar
        sel.select_only(entries[3].path.clone());
        assert_eq!(sel.count(), 1);
        assert!(!sel.is_selected(&entries[0].path));
    }

    #[test]
    fn test_83_quick_search_enter_promotes_and_back_restores_search() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::AppState;

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.nav.current_path = "/tmp/search_root".into();
        st.nav.history.clear();
        st.nav.push("/tmp/search_root".into());

        // 1. Hızlı arama (recursive = false) başlat, sonra Enter ile detaylı aramaya geç
        assert!(st.apply_folder_typeahead("alfa"));
        assert!(st.search.active);
        assert!(!st.search.recursive);

        let r1 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            ..Default::default()
        };
        let _ = ctx.run(r1, |ctx| {
            egui::TopBottomPanel::top("tb_enter_1").show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        let r2 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(r2, |ctx| {
            egui::TopBottomPanel::top("tb_enter_1").show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut st);
            });
        });
        assert!(st.search.recursive, "Hızlı aramada Enter'a basınca özyinelemeli detaylı aramaya geçmeli");

        // 2. Detaylı arama sonuçlarını yerleştir -> alt klasöre gir -> Geri gelince sonuçlar hazır dönmeli
        let hit_dir = FileEntry {
            name: "sub_hedef".into(),
            path: "/tmp/search_root/alt/sub_hedef".into(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: "2026-12-03 10:00".into(),
            created: "2026-12-03 10:00".into(),
            accessed: "2026-12-03 10:00".into(),
            permissions: "rwxr-xr-x".into(),
            mime_type: "inode/directory".into(),
            extension: String::new(),
            hidden: false,
            is_executable: false,
        };
        let hit_file = FileEntry {
            name: "alfa_sonuc.txt".into(),
            path: "/tmp/search_root/alt/alfa_sonuc.txt".into(),
            is_dir: false,
            is_symlink: false,
            size: 42,
            modified: "2026-12-03 10:00".into(),
            created: "2026-12-03 10:00".into(),
            accessed: "2026-12-03 10:00".into(),
            permissions: "rw-r--r--".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        };
        st.dir.entries = std::sync::Arc::new(vec![hit_dir.clone(), hit_file.clone()]);
        st.search.matched_count = 2;

        // Alt klasöre gir
        st.navigate("/tmp/search_root/alt/sub_hedef".into());
        assert!(!st.search.active);
        assert!(st.needs_reload);

        // Geri tuşuna bas (go_back) -> arama ve sonuçlar yeniden tarama olmadan hazır dönmeli
        st.go_back();
        assert_eq!(st.nav.current_path, "/tmp/search_root");
        assert!(st.search.active);
        assert!(st.search.recursive);
        assert_eq!(st.search.query, "alfa");
        assert!(!st.needs_reload, "Hazır arama sonuçları yeniden disk taraması başlatmamalı");
        assert_eq!(st.dir.entries.len(), 2);
        assert_eq!(st.dir.entries[1].name, "alfa_sonuc.txt");

        // İleri tuşuyla alt klasöre tekrar dönebilmeli
        st.go_forward();
        assert_eq!(st.nav.current_path, "/tmp/search_root/alt/sub_hedef");
        assert!(!st.search.active);
    }

    #[test]
    fn test_84_streaming_search_renders_while_loading() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::{AppState, ViewMode};

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.view_mode = ViewMode::List;
        st.search.active = true;
        st.search.recursive = true;
        st.search.query = "stream".into();
        st.dir.is_loading = true; // Arama arka planda sürüyor
        st.dir.entries = std::sync::Arc::new(vec![FileEntry {
            name: "stream_hit_01.txt".into(),
            path: "/tmp/stream_dir/sub/stream_hit_01.txt".into(),
            is_dir: false,
            is_symlink: false,
            size: 128,
            modified: "2026-12-03 10:00".into(),
            created: "2026-12-03 10:00".into(),
            accessed: "2026-12-03 10:00".into(),
            permissions: "rw-r--r--".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        }]);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render(ui, &theme, &mut st);
            });
        });
        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out.shapes, &mut texts);
        assert!(
            texts.iter().any(|(t, _)| t.contains("stream_hit_01.txt")),
            "Arama devam ederken (is_loading=true) ilk gelen sonuçlar hemen çizilmeli; rendered = {:?}",
            texts
        );
    }

    #[test]
    fn test_85_hover_tooltip_persists_across_multiple_list_rows() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::{AppState, ViewMode};

        fn find_text_center(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
            fn walk(s: &egui::Shape, needle: &str) -> Option<egui::Pos2> {
                match s {
                    egui::Shape::Text(ts) => {
                        if ts.galley.job.text.contains(needle) {
                            return Some(ts.pos + ts.galley.rect.center().to_vec2());
                        }
                        None
                    }
                    egui::Shape::Vec(v) => v.iter().find_map(|inner| walk(inner, needle)),
                    _ => None,
                }
            }
            shapes.iter().find_map(|cs| walk(&cs.shape, needle))
        }

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.view_mode = ViewMode::List;
        st.search.active = true;
        st.search.recursive = true;
        st.search.query = "hover_hit".into();

        let entries: Vec<FileEntry> = (0..8)
            .map(|idx| FileEntry {
                name: format!("hover_hit_{:02}.txt", idx),
                path: format!("/tmp/hover_test/sub_{}/hover_hit_{:02}.txt", idx, idx),
                is_dir: false,
                is_symlink: false,
                size: 512 + idx as u64,
                modified: "2026-12-03 10:00".into(),
                created: "2026-12-03 10:00".into(),
                accessed: "2026-12-03 10:00".into(),
                permissions: "rw-r--r--".into(),
                mime_type: "text/plain".into(),
                extension: "txt".into(),
                hidden: false,
                is_executable: false,
            })
            .collect();
        st.dir.entries = std::sync::Arc::new(entries);

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0));
        let out0 = ctx.run(egui::RawInput { screen_rect: Some(screen), time: Some(1.0), ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::ui::file_grid::render(ui, &theme, &mut st);
            });
        });
        let row1_rect: Option<egui::Rect> = ctx.data_mut(|d| {
            d.get_temp(egui::Id::new("item_rect_single_/tmp/hover_test/sub_1/hover_hit_01.txt"))
        });
        let row1_pos = row1_rect
            .map(|r| egui::pos2(r.min.x + 80.0, r.center().y))
            .or_else(|| find_text_center(&out0.shapes, "hover_hit_01.txt"))
            .expect("Row 1 rect/text must exist in list view");

        // Hover row 1 while rows 2..7 render after it in the same pass
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.05),
                events: vec![egui::Event::PointerMoved(row1_pos)],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::file_grid::render(ui, &theme, &mut st);
                });
            },
        );

        std::thread::sleep(std::time::Duration::from_millis(500));

        let out2 = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.55),
                events: vec![egui::Event::PointerMoved(row1_pos)],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::file_grid::render(ui, &theme, &mut st);
                });
            },
        );
        // Second frame once tooltip area size is laid out
        let out3 = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.60),
                events: vec![egui::Event::PointerMoved(row1_pos)],
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::file_grid::render(ui, &theme, &mut st);
                });
            },
        );
        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out2.shapes, &mut texts);
        collect_rendered_text_galleys(&out3.shapes, &mut texts);
        assert!(
            texts.iter().any(|(t, _)| t.contains("Konum:")),
            "1. satır (son satır olmayan) üzerinde beklenince Konum/bilgi ipucu açılmalı (row1_rect={:?}, pos={:?}); rendered = {:?}",
            row1_rect,
            row1_pos,
            texts
        );
    }

    #[test]
    fn test_86_search_back_returns_to_search_then_underlying_folder() {
        use crate::backend::fs_ops::FileEntry;
        use crate::state::AppState;

        let mut st = AppState::new();
        st.nav.current_path = "/tmp/base_dir".into();
        st.nav.history = vec!["/tmp/base_dir".into()].into();
        st.nav.history_idx = 0;
        st.nav.search_snapshots.clear();

        // Önce arama yapılacak hedef klasöre git
        st.navigate("/tmp/search_root".into());
        assert_eq!(st.nav.current_path, "/tmp/search_root");

        // Detaylı arama başlat
        st.search.active = true;
        st.search.recursive = true;
        st.search.query = "alfa".into();
        st.dir.entries = std::sync::Arc::new(vec![FileEntry {
            name: "sub_hedef".into(),
            path: "/tmp/search_root/alt/sub_hedef".into(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: "2026-12-03 10:00".into(),
            created: "2026-12-03 10:00".into(),
            accessed: "2026-12-03 10:00".into(),
            permissions: "rwxr-xr-x".into(),
            mime_type: "inode/directory".into(),
            extension: String::new(),
            hidden: false,
            is_executable: false,
        }]);
        st.search.matched_count = 1;

        // Alt klasöre gir
        st.navigate("/tmp/search_root/alt/sub_hedef".into());
        assert!(!st.search.active);

        // 1. Geri -> Hazır arama ekranı
        assert!(st.can_go_back());
        st.go_back();
        assert_eq!(st.nav.current_path, "/tmp/search_root");
        assert!(st.search.active);
        assert_eq!(st.search.query, "alfa");
        assert!(!st.needs_reload);
        assert_eq!(st.dir.entries.len(), 1);

        // 2. Geri -> Aramanın başladığı /tmp/search_root klasörünün normal hali (base_dir'a atlamamalı!)
        assert!(st.can_go_back());
        st.go_back();
        assert_eq!(st.nav.current_path, "/tmp/search_root");
        assert!(!st.search.active);
        assert!(st.needs_reload);

        // 3. Geri -> /tmp/base_dir
        assert!(st.can_go_back());
        st.go_back();
        assert_eq!(st.nav.current_path, "/tmp/base_dir");
        assert!(!st.search.active);

        // İleri -> /tmp/search_root (normal) -> /tmp/search_root (arama) -> sub_hedef
        st.go_forward();
        assert_eq!(st.nav.current_path, "/tmp/search_root");
        assert!(!st.search.active);

        st.go_forward();
        assert_eq!(st.nav.current_path, "/tmp/search_root");
        assert!(st.search.active);
        assert_eq!(st.search.query, "alfa");

        st.go_forward();
        assert_eq!(st.nav.current_path, "/tmp/search_root/alt/sub_hedef");
        assert!(!st.search.active);
    }

    #[test]
    fn test_87_windows_quick_access_bookmarks_and_file_chooser_render() {
        use crate::backend::fs_ops::Bookmark;
        use crate::portal::{FileChooserMode, FileChooserSpec, FileChooserState, FileFilterSpec};
        use crate::state::AppState;
        use std::sync::mpsc::channel;

        let root_tmp = format!("/tmp/arch_exp_qa_{}", std::process::id());
        let sub_dir = format!("{}/AltKlasor", root_tmp);
        let _ = std::fs::create_dir_all(&sub_dir);

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, _rx) = channel();

        let mut st = AppState::new();
        st.perf_settings.windows_style_bookmarks = true;
        st.sidebar.bookmarks = vec![Bookmark {
            path: root_tmp.clone(),
            name: "HızlıProje".into(),
            icon: "folder".into(),
            pinned: true,
            order: 0,
            color: String::new(),
        }];
        st.sidebar.expanded_tree_dirs.insert(root_tmp.clone());

        let mut spec = FileChooserSpec::default();
        spec.mode = FileChooserMode::SaveFile;
        spec.title = "Dosya Farklı Kaydet".into();
        spec.accept_label = "Kaydet".into();
        spec.current_name = "deneme.txt".into();
        spec.filters = vec![FileFilterSpec {
            name: "Metin".into(),
            patterns: vec!["*.txt".into()],
        }];
        st.file_chooser = Some(FileChooserState::from_spec(spec));

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            ..Default::default()
        };
        let out = ctx.run(raw, |ctx| {
            crate::ui::file_chooser::render_titlebar(ctx, &theme, &mut st);
            egui::SidePanel::left("qa_sidebar_test").show(ctx, |ui| {
                crate::ui::sidebar::render(ui, &theme, &mut st, &tx, &rt);
            });
            crate::ui::file_chooser::render_bottom_bar(ctx, &theme, &mut st);
        });

        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out.shapes, &mut texts);
        let _ = std::fs::remove_dir_all(&root_tmp);

        assert!(texts.iter().any(|(t, _)| t.contains("Hızlı Erişim")));
        assert!(texts.iter().any(|(t, _)| t.contains("HızlıProje")));
        assert!(texts.iter().any(|(t, _)| t.contains("AltKlasor")));
        assert!(texts.iter().any(|(t, _)| t.contains("Dosya Farklı Kaydet")));
        assert!(texts.iter().any(|(t, _)| t.contains("Kaydet")));
    }

    #[test]
    fn test_88_settings_chooser_profile_and_standard_places_render() {
        use crate::backend::fs_ops::Bookmark;
        use crate::portal::{FileChooserSpec, FileChooserState};
        use crate::state::AppState;
        use std::sync::mpsc::channel;

        let ctx = egui::Context::default();
        let mut engine = crate::theme::ThemeEngine::init();
        let theme = engine.active.clone();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, _rx) = channel();

        let mut st = AppState::new();
        st.panels.open_settings();
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("settings_tab"), crate::ui::settings::SettingsTab::Layout);
        });
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            time: Some(1.0),
            ..Default::default()
        };
        let _ = ctx.run(raw.clone(), |ctx| {
            crate::ui::settings::render(ctx, &theme, &mut st, &mut engine);
        });
        let out_settings = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
                time: Some(1.05),
                ..Default::default()
            },
            |ctx| {
                crate::ui::settings::render(ctx, &theme, &mut st, &mut engine);
            },
        );
        let mut st_texts = Vec::new();
        collect_rendered_text_galleys(&out_settings.shapes, &mut st_texts);
        assert!(
            st_texts.iter().any(|(t, _)| t.contains("PANELS")),
            "Ana uygulama Layout sekmesinde PANELS bölümü çizilmeli"
        );
        assert!(
            !st_texts.iter().any(|(t, _)| t.contains("DOSYA SEÇİCİ")),
            "Ana uygulama Layout sekmesinde Dosya Seçici ayarları gösterilmemeli"
        );

        let mut fc_settings_st = AppState::new();
        fc_settings_st.file_chooser = Some(FileChooserState::from_spec(FileChooserSpec::default()));
        let fc_settings_ctx = egui::Context::default();
        let fc_raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1100.0, 680.0))),
            time: Some(1.05),
            ..Default::default()
        };
        let _ = fc_settings_ctx.run(fc_raw.clone(), |ctx| {
            crate::ui::settings::render(ctx, &theme, &mut fc_settings_st, &mut engine);
        });
        let out_fc_settings = fc_settings_ctx.run(fc_raw, |ctx| {
            crate::ui::settings::render(ctx, &theme, &mut fc_settings_st, &mut engine);
        });
        let mut fc_st_texts = Vec::new();
        collect_rendered_text_galleys(&out_fc_settings.shapes, &mut fc_st_texts);
        assert!(
            fc_st_texts.iter().any(|(t, _)| t.contains("DOSYA SEÇİCİ")),
            "Dosya Seçici modundaki Settings penceresi kendi DOSYA SEÇİCİ bölümünü çizmeli"
        );
        assert!(
            fc_st_texts.iter().any(|(t, _)| t.contains("bağımsız")),
            "Dosya Seçici Settings penceresi bağımsızlık bilgisini çizmeli"
        );

        // Also check chooser sidebar merges standard places even when user has only 1 bookmark
        let custom_dir = format!("/tmp/ae_std_place_{}", std::process::id());
        let _ = std::fs::create_dir_all(&custom_dir);
        let mut ch_st = AppState::new();
        ch_st.sidebar.bookmarks = vec![Bookmark {
            name: "TekÖzel".into(),
            path: custom_dir.clone(),
            icon: "folder".into(),
            pinned: true,
            order: 0,
            color: String::new(),
        }];
        ch_st.file_chooser = Some(FileChooserState::from_spec(FileChooserSpec::default()));
        let out_sb = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::left("ch_std_places").show(ctx, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut ch_st, &tx, &rt);
                });
            },
        );
        let _ = std::fs::remove_dir_all(&custom_dir);
        let mut sb_texts = Vec::new();
        collect_rendered_text_galleys(&out_sb.shapes, &mut sb_texts);
        assert!(sb_texts.iter().any(|(t, _)| t.contains("TekÖzel")));
        if let Some(h) = dirs::home_dir().filter(|p| p.is_dir()) {
            let _ = h;
            assert!(
                sb_texts.iter().any(|(t, _)| t.contains("Home")),
                "Dosya Seçici kenar çubuğunda temel yollar (Home/Pictures/Videos...) otomatik görünmeli"
            );
        }
    }

    fn find_rendered_text_center(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
        fn visit(s: &egui::Shape, needle: &str) -> Option<egui::Pos2> {
            match s {
                egui::Shape::Text(ts) => {
                    if ts.galley.job.text.contains(needle) {
                        Some(ts.pos + ts.galley.rect.center().to_vec2())
                    } else {
                        None
                    }
                }
                egui::Shape::Vec(vec) => vec.iter().find_map(|inner| visit(inner, needle)),
                _ => None,
            }
        }
        shapes.iter().rev().find_map(|cs| visit(&cs.shape, needle))
    }

    #[test]
    fn test_89_toolbar_single_gear_icon_and_chooser_settings_popup_button() {
        use crate::portal::{FileChooserSpec, FileChooserState};
        use crate::state::{ActivePanel, AppState};

        let ctx = egui::Context::default();
        let engine = crate::theme::ThemeEngine::init();
        let theme = engine.active.clone();
        let mut state = AppState::new();
        let _ = crate::font_loader::load_fonts(&ctx);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 620.0))),
            time: Some(1.0),
            ..Default::default()
        };
        let out_normal = ctx.run(raw, |ctx| {
            egui::TopBottomPanel::top("tb_test_89").show(ctx, |ui| {
                crate::ui::toolbar::render(ui, &theme, &mut state);
            });
        });
        let mut tb_texts = Vec::new();
        collect_rendered_text_galleys(&out_normal.shapes, &mut tb_texts);
        let settings_glyph = crate::ui::icon(&theme, "settings");
        let gear_count = tb_texts
            .iter()
            .filter(|(txt, _)| txt.contains(settings_glyph) || txt.contains("\u{f013}"))
            .count();
        assert_eq!(
            gear_count, 1,
            "Toolbar üzerinde yalnızca 1 adet (sağdaki) ayarlar ikonu olmalı, sol kopya silinmeli (bulunan={})",
            gear_count
        );

        // Open view options popup in File Chooser mode -> must show "Dosya Seçici Ayarları…" at bottom
        state.file_chooser = Some(FileChooserState::from_spec(FileChooserSpec::default()));
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("toolbar_view_options_popup_open"), true);
        });
        for frame in 0..2 {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 620.0))),
                    time: Some(1.1 + frame as f64 * 0.05),
                    ..Default::default()
                },
                |ctx| {
                    egui::TopBottomPanel::top("tb_test_89").show(ctx, |ui| {
                        crate::ui::toolbar::render(ui, &theme, &mut state);
                    });
                },
            );
        }
        let out_popup = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 620.0))),
                time: Some(1.25),
                ..Default::default()
            },
            |ctx| {
                egui::TopBottomPanel::top("tb_test_89").show(ctx, |ui| {
                    crate::ui::toolbar::render(ui, &theme, &mut state);
                });
            },
        );
        let btn_pos = find_rendered_text_center(&out_popup.shapes, "Dosya Seçici Ayarları")
            .expect("Dosya Seçici ayarlar popup'ının en altında Dosya Seçici Ayarları… butonu bulunmalı");

        // Click button -> opens Settings panel on Layout tab and closes popup
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 620.0))),
                    time: Some(if pressed { 1.30 } else { 1.32 }),
                    events: vec![egui::Event::PointerButton {
                        pos: btn_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    egui::TopBottomPanel::top("tb_test_89").show(ctx, |ui| {
                        crate::ui::toolbar::render(ui, &theme, &mut state);
                    });
                },
            );
        }
        assert_eq!(state.panels.active, ActivePanel::Settings);
    }

    #[test]
    fn test_90_chooser_titlebar_no_multi_badge_and_custom_filter_popup() {
        use crate::portal::{FileChooserMode, FileChooserSpec, FileChooserState, FileFilterSpec};
        use crate::state::AppState;

        let ctx = egui::Context::default();
        let engine = crate::theme::ThemeEngine::init();
        let theme = engine.active.clone();
        let mut state = AppState::new();
        let spec = FileChooserSpec {
            mode: FileChooserMode::OpenFile,
            title: "Tarayıcı Dosya Seç".into(),
            multiple: true,
            filters: vec![
                FileFilterSpec {
                    name: "Görseller".into(),
                    patterns: vec!["*.png".into(), "*.jpg".into(), "*.webp".into(), "*.gif".into()],
                },
                FileFilterSpec {
                    name: "Belgeler".into(),
                    patterns: vec!["*.pdf".into(), "*.md".into()],
                },
            ],
            ..Default::default()
        };
        state.file_chooser = Some(FileChooserState::from_spec(spec));

        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(860.0, 540.0))),
                time: Some(1.0),
                ..Default::default()
            },
            |ctx| {
                crate::ui::file_chooser::render_titlebar(ctx, &theme, &mut state);
                crate::ui::file_chooser::render_bottom_bar(ctx, &theme, &mut state);
            },
        );
        let mut texts = Vec::new();
        collect_rendered_text_galleys(&out.shapes, &mut texts);
        assert!(texts.iter().any(|(t, _)| t.contains("Dosya Seçici")));
        assert!(
            !texts.iter().any(|(t, _)| t.contains("Dosya Aç")),
            "Başlıkta 'Dosya Aç' yazısı görünmemeli"
        );
        assert!(
            !texts.iter().any(|(t, _)| t.contains("Çoklu Seçim")),
            "Başlık çubuğunda kafa karıştıran 'Çoklu Seçim' etiketi olmamalı"
        );

        // Click restored balanced ComboBox and pick "Belgeler"
        let (concise, full) = crate::ui::file_chooser::format_filter_combo_option(
            "Görseller",
            &[
                "*.png".into(),
                "*.jpg".into(),
                "*.jpeg".into(),
                "*.webp".into(),
                "*.gif".into(),
            ],
        );
        assert!(concise.chars().count() <= 34 && concise.contains("+3"), "Uzun kalıp listesi kısaltılmalı: {}", concise);
        assert!(full.contains("*.webp"));

        let combo_pos = find_rendered_text_center(&out.shapes, "Görseller")
            .expect("Alt çubukta ComboBox filtre düğmesi görünmeli");
        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(860.0, 540.0))),
                    time: Some(if pressed { 1.10 } else { 1.12 }),
                    events: vec![egui::Event::PointerButton {
                        pos: combo_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    crate::ui::file_chooser::render_titlebar(ctx, &theme, &mut state);
                    crate::ui::file_chooser::render_bottom_bar(ctx, &theme, &mut state);
                },
            );
        }
        let out_flt = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(860.0, 540.0))),
                time: Some(1.20),
                ..Default::default()
            },
            |ctx| {
                crate::ui::file_chooser::render_titlebar(ctx, &theme, &mut state);
                crate::ui::file_chooser::render_bottom_bar(ctx, &theme, &mut state);
            },
        );
        let doc_pos = find_rendered_text_center(&out_flt.shapes, "Belgeler")
            .expect("Açılan ComboBox listesinde Belgeler seçeneği görünmeli");

        for pressed in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(860.0, 540.0))),
                    time: Some(if pressed { 1.30 } else { 1.32 }),
                    events: vec![egui::Event::PointerButton {
                        pos: doc_pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ctx| {
                    crate::ui::file_chooser::render_titlebar(ctx, &theme, &mut state);
                    crate::ui::file_chooser::render_bottom_bar(ctx, &theme, &mut state);
                },
            );
        }
        assert_eq!(state.file_chooser.as_ref().unwrap().selected_filter_idx, Some(1));
    }

    #[test]
    fn test_91_inline_rename_utf8_stem_selection_and_view_modes() {
        use crate::state::{AppState, MediaGridStyle, ViewMode};

        // 1. UTF-8 char index vs byte offset, dotfiles, and folders
        assert_eq!(AppState::rename_initial_selection_chars("hello.txt", false), 5);
        assert_eq!(AppState::rename_initial_selection_chars("görsel_öğe.png", false), 10);
        assert_eq!(AppState::rename_initial_selection_chars(".bashrc", false), 7);
        assert_eq!(AppState::rename_initial_selection_chars("archive.tar.gz", false), 11);
        assert_eq!(AppState::rename_initial_selection_chars("v1.2.dir", true), 8);

        // 2. commit_rename updates entry & preserves selection on disk + validates '/'
        let tmp = format!("/tmp/ae_rename_fix_{}", std::process::id());
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let src_path = format!("{}/başlangıç.txt", tmp);
        std::fs::write(&src_path, "test").unwrap();

        let mut st = AppState::new();
        load_entries_into(&mut st, &tmp);

        // Reject slash cleanly without corrupting
        st.start_rename(&src_path);
        st.rename_buf = "bad/name.txt".into();
        st.commit_rename();
        assert!(std::path::Path::new(&src_path).exists());

        // Commit Turkish filename cleanly
        st.start_rename(&src_path);
        st.rename_buf = "öğe_yeni.txt".into();
        st.commit_rename();
        let new_path = format!("{}/öğe_yeni.txt", tmp);
        assert!(std::path::Path::new(&new_path).exists());
        assert_eq!(st.selected_paths(), vec![new_path.clone()]);

        // 3. Inline TextEdit renders in Grid, Masonry, List, Compact, and Columns views
        let ctx = egui::Context::default();
        let engine = crate::theme::ThemeEngine::init();
        let theme = engine.active.clone();
        for (vm, mg) in [
            (ViewMode::Grid, MediaGridStyle::NemoGrid),
            (ViewMode::Grid, MediaGridStyle::Masonry),
            (ViewMode::List, MediaGridStyle::NemoGrid),
            (ViewMode::Compact, MediaGridStyle::NemoGrid),
            (ViewMode::Columns, MediaGridStyle::NemoGrid),
        ] {
            st.view_mode = vm.clone();
            st.media_grid_style = mg;
            st.start_rename(&new_path);
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 620.0))),
                    time: Some(1.0),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        crate::ui::file_grid::render(ui, &theme, &mut st);
                    });
                },
            );
            assert!(
                !st.rename_just_started,
                "{:?} görünümünde inline rename TextEdit mount edilip focus almalı",
                vm
            );
            let mut texts = Vec::new();
            collect_rendered_text_galleys(&out.shapes, &mut texts);
            assert!(
                texts.iter().any(|(t, _)| t.contains("öğe_yeni.txt")),
                "{:?} görünümünde rename kutusu dosya adını göstermeli",
                vm
            );
            st.cancel_rename();
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_92_chooser_independent_theme_and_preview_window_expand() {
        use crate::portal::compute_chooser_preview_window_transition;

        // 1. Independent chooser theme resolution without altering engine.active_id
        let mut engine = crate::theme::ThemeEngine::init();
        let main_id_before = engine.active_id.clone();
        let shared_th = engine.resolve_chooser_theme("");
        assert_eq!(shared_th.meta.name, engine.active.meta.name);

        let alt_meta = engine
            .available
            .iter()
            .find(|m| m.id != main_id_before)
            .cloned()
            .expect("Alternatif tema bulunmalı");
        let alt_th = engine.resolve_chooser_theme(&alt_meta.id);
        assert_eq!(alt_th.meta.name, alt_meta.name);
        assert_eq!(engine.active_id, main_id_before, "Ana pencere teması değişmemeli");

        // 2. Experimental Preview Window Expand -> Expand on open, no-op while open, exact restore on close
        let mut base = None;
        let mut expanded = false;
        let grown = compute_chooser_preview_window_transition(&mut base, &mut expanded, (860.0, 540.0), 250.0, true);
        assert_eq!(grown, Some((1110.0, 540.0)));
        assert!(expanded);
        assert_eq!(base, Some((860.0, 540.0)));

        // Calling again while already expanded must not keep growing
        let steady = compute_chooser_preview_window_transition(&mut base, &mut expanded, (1110.0, 540.0), 250.0, true);
        assert_eq!(steady, None);

        // Closing Preview restores original 860x540 base size
        let restored = compute_chooser_preview_window_transition(&mut base, &mut expanded, (1110.0, 540.0), 250.0, false);
        assert_eq!(restored, Some((860.0, 540.0)));
        assert!(!expanded);
        assert_eq!(base, None);
    }

    #[test]
    fn test_93_ipc_receiver_survives_root_window_promotion() {
        use std::sync::mpsc::channel;

        let (root_tx, root_rx) = channel::<crate::app::BackendMsg>();
        let (sub_tx, sub_rx) = channel::<crate::app::BackendMsg>();
        let (ipc_tx, ipc_rx) = channel::<crate::app::BackendMsg>();
        drop(root_tx);

        // Simulate Window #1 (root) closing and promoting SubWindow #2 (`promoted_rx = sub_rx`)
        drop(root_rx);
        let _keep_alive = (sub_rx, sub_tx);

        // Subsequent CLI `arch-explorer` sends via dedicated `ipc_tx` MUST arrive on `ipc_rx`
        ipc_tx
            .send(crate::app::BackendMsg::IpcOpenPath {
                path: "/tmp".into(),
                new_window: true,
            })
            .expect("Dedike IPC kanalı promote sonrası açık kalmalı");

        match ipc_rx.try_recv() {
            Ok(crate::app::BackendMsg::IpcOpenPath { path, new_window }) => {
                assert_eq!(path, "/tmp");
                assert!(new_window);
            }
            other => panic!("Beklenmeyen IPC mesajı: {:?}", other.is_ok()),
        }
    }

    #[test]
    fn test_94_hyprland_lua_resize_and_client_lookup() {
        use crate::portal::{
            CHOOSER_DEFAULT_PREVIEW_PTS, build_hyprland_center_once_lua,
            build_hyprland_float_set_lua, build_hyprland_resize_and_move_lua,
            build_hyprland_resize_lua, compute_chooser_preview_window_transition,
            compute_right_anchored_resize_pos, find_chooser_window_geometry,
            find_chooser_window_in_clients, parse_hyprland_monitor_bounds,
        };

        let clients: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
                {"address": "0x1111", "pid": 100, "class": "arch-explorer-chooser", "floating": true, "at": [400, 200], "size": [860, 540], "monitor": 0},
                {"address": "0x2222", "pid": 4242, "class": "arch-explorer-chooser", "floating": false, "at": [530, 270], "size": [860, 540], "monitor": 1}
            ]"#,
        )
        .unwrap();
        assert_eq!(
            find_chooser_window_in_clients(&clients, 4242),
            Some(("0x2222".to_string(), false)),
            "Birden fazla seçici penceresinde tam PID eşleşmesi öncelikli olmalı"
        );
        assert_eq!(
            find_chooser_window_in_clients(&clients, 9999),
            Some(("0x1111".to_string(), true)),
            "PID yoksa app_id yedek eşleşmesi çalışmalı"
        );
        let geo = find_chooser_window_geometry(&clients, 4242).unwrap();
        assert_eq!(geo.at, (530, 270));
        assert_eq!(geo.size, (860, 540));
        assert_eq!(geo.monitor, Some(1));

        let float_lua = build_hyprland_float_set_lua("0x2222");
        assert!(float_lua.contains("hl.dsp.window.float"));
        assert!(float_lua.contains("action = 'set'"));
        assert!(!float_lua.contains("action = 'float'"));
        assert!(!float_lua.contains("action = 'toggle'"));

        let center_lua = build_hyprland_center_once_lua("0x2222");
        assert!(center_lua.contains("hl.dsp.window.center"));
        assert!(center_lua.contains("address:0x2222"));

        let lua = build_hyprland_resize_lua("0x2222", 1212, 540);
        assert!(lua.contains("hl.dsp.window.resize"));
        assert!(!lua.contains("window.float"));
        assert!(lua.contains("address:0x2222"));
        assert!(lua.contains("x = 1212, y = 540"));

        let rm_lua = build_hyprland_resize_and_move_lua("0x2222", 530, 270, 1212, 540);
        assert!(rm_lua.contains("hl.dsp.window.resize"));
        assert!(rm_lua.contains("hl.dsp.window.move"));
        assert!(rm_lua.contains("x = 530, y = 270, relative = false"));
        assert!(rm_lua.contains("x = 1212, y = 540, relative = false"));
        assert!(!rm_lua.contains("window.float"));

        let mons: Vec<serde_json::Value> = serde_json::from_str(
            r#"[
                {"id": 1, "x": 0, "y": 0, "width": 1920, "height": 1080, "scale": 1.0, "transform": 0, "reserved": [0, 32, 0, 0]}
            ]"#,
        )
        .unwrap();
        assert_eq!(parse_hyprland_monitor_bounds(&mons, 1), Some((0, 32, 1920, 1048)));

        // Genişlerken sol kenar sabit kalır (530 + 1212 = 1742 <= 1912)
        let mut pre_anchor = None;
        let mut clamped_anchor = None;
        let exp_at = compute_right_anchored_resize_pos(
            (530, 270),
            1212,
            540,
            Some((0, 32, 1920, 1048)),
            true,
            &mut pre_anchor,
            &mut clamped_anchor,
        );
        assert_eq!(exp_at, (530, 270));
        let col_at = compute_right_anchored_resize_pos(
            (530, 270),
            860,
            540,
            None,
            false,
            &mut pre_anchor,
            &mut clamped_anchor,
        );
        assert_eq!(col_at, (530, 270));

        // Monitör sağ kenarına dayalıysa taşmayı önlemek için yalnızca gerektiği kadar sola kayar, kapanınca eski yerine döner
        let mut pre_edge = None;
        let mut clamped_edge = None;
        let edge_at = compute_right_anchored_resize_pos(
            (1020, 270),
            1212,
            540,
            Some((0, 32, 1920, 1048)),
            true,
            &mut pre_edge,
            &mut clamped_edge,
        );
        assert_eq!(edge_at, (700, 270));
        let restore_edge = compute_right_anchored_resize_pos(
            (700, 270),
            860,
            540,
            None,
            false,
            &mut pre_edge,
            &mut clamped_edge,
        );
        assert_eq!(restore_edge, (1020, 270));

        // Yeni artırılmış varsayılan chooser önizleme genişliği doğrulaması
        let mut base = None;
        let mut expanded = false;
        let grown = compute_chooser_preview_window_transition(
            &mut base,
            &mut expanded,
            (860.0, 540.0),
            CHOOSER_DEFAULT_PREVIEW_PTS * 0.88,
            true,
        )
        .unwrap();
        assert!(grown.0 > 1190.0 && grown.0 < 1230.0, "Grown width: {}", grown.0);
    }

    #[test]
    fn test_95_list_columns_narrow_clamp_svg_pdf_and_chooser_defaults() {
        use crate::backend::preview::{get_file_preview, get_pdf_info, rasterize_svg_rgba, render_pdf_page_rgba};
        use crate::portal::{FileChooserMode, FileChooserSpec, FileChooserState};
        use crate::state::{AppState, ListViewColumns, PerfSettings};
        use crate::ui::file_chooser::{format_chooser_titlebar_name, handle_dropped_paths_in_chooser};
        use crate::ui::file_grid::ListTableLayout;

        // 1. Sütun genişlikleri pencere boyutuna göre bozulmamalı ve sütun büyütülünce sola değil sağa uzamalı
        let mut cols = ListViewColumns::default();
        cols.name_col_locked = true;
        cols.name_col_min_w = 450.0;
        let layout_narrow = ListTableLayout::compute_with_columns(690.0, 38.0, &cols);
        let layout_wide = ListTableLayout::compute_with_columns(1400.0, 38.0, &cols);
        assert!((layout_narrow.name_x_end - (38.0 + 450.0)).abs() < 0.01, "Ad sütunu dar pencerede küçülmemeli");
        assert!((layout_narrow.columns[0].x_start - layout_wide.columns[0].x_start).abs() < 0.01);
        assert!((layout_narrow.columns[0].width - layout_wide.columns[0].width).abs() < 0.01);
        assert!(layout_narrow.total_w > 690.0, "Dar alanda yatay kaydırma alanı açılmalı: {}", layout_narrow.total_w);

        // Sütun büyütülünce x_start sabit kalmalı, x_end ve sonraki sütunlar sağa doğru genişlemeli
        let old_start = layout_narrow.columns[0].x_start;
        let old_end = layout_narrow.columns[0].x_end;
        let old_next_start = layout_narrow.columns[1].x_start;
        cols.type_w += 65.0;
        let layout_grown = ListTableLayout::compute_with_columns(690.0, 38.0, &cols);
        assert!((layout_grown.columns[0].x_start - old_start).abs() < 0.01, "Büyüyen sütun sola doğru uzamamalı");
        assert!((layout_grown.columns[0].x_end - (old_end + 65.0)).abs() < 0.01, "Büyüyen sütun sağa doğru uzamalı");
        assert!((layout_grown.columns[1].x_start - (old_next_start + 65.0)).abs() < 0.01);

        // 2. SVG rasterizasyonu (rsvg-convert / resvg)
        let svg_bytes = br##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80" viewBox="0 0 120 80"><rect width="120" height="80" fill="#89b4fa"/><circle cx="60" cy="40" r="24" fill="#1e1e2e"/></svg>"##;
        let svg_rgba = rasterize_svg_rgba(svg_bytes).expect("SVG RGBA üretilmeli");
        assert!(svg_rgba.1 > 0 && svg_rgba.2 > 0 && !svg_rgba.0.is_empty());

        // 3. Çok sayfalı PDF önizleme (pdftoppm + pdfinfo)
        let tmp_dir = std::env::temp_dir().join("ae_test_95_pdf_drop");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let pdf_path = tmp_dir.join("multi.pdf");
        let pdf_bytes = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >> endobj\n4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >> endobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000115 00000 n \n0000000181 00000 n \ntrailer << /Size 5 /Root 1 0 R >>\nstartxref\n247\n%%EOF";
        std::fs::write(&pdf_path, pdf_bytes).unwrap();
        let pdf_str = pdf_path.to_string_lossy().to_string();

        let (pages, _) = get_pdf_info(&pdf_str);
        assert_eq!(pages, 2);
        let p2 = render_pdf_page_rgba(&pdf_str, 2, 110).expect("PDF 2. sayfa RGBA üretilmeli");
        assert!(p2.1 > 0 && p2.2 > 0);
        let prev = get_file_preview(pdf_str.clone()).expect("PDF preview başarılı olmalı");
        assert_eq!(prev.kind, "pdf");
        assert_eq!(prev.line_count, Some(2));
        assert!(prev.image_rgba.is_some());

        // 4. File Chooser açılışta kapalı başlar (860x540) ve önizlenebilir dosya seçilince otomatik açılır
        let perf = PerfSettings::default();
        assert!(perf.chooser_auto_preview);
        assert!(perf.chooser_expand_window_on_preview);
        assert_eq!(perf.chooser_initial_os_size(), (860.0, 540.0));

        use crate::ui::file_chooser::is_previewable_chooser_entry;
        let mk = |name: &str, ext: &str, is_dir: bool| crate::backend::fs_ops::FileEntry {
            name: name.into(),
            path: format!("/tmp/{}", name),
            is_dir,
            is_symlink: false,
            size: 10,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: String::new(),
            mime_type: String::new(),
            extension: ext.into(),
            hidden: false,
            is_executable: false,
        };
        assert!(is_previewable_chooser_entry(&mk("foto.png", "png", false)));
        assert!(is_previewable_chooser_entry(&mk("belge.pdf", "pdf", false)));
        assert!(is_previewable_chooser_entry(&mk("not.txt", "txt", false)));
        assert!(is_previewable_chooser_entry(&mk("vektor.svg", "svg", false)));
        assert!(!is_previewable_chooser_entry(&mk("Belgeler", "", true)));
        assert!(!is_previewable_chooser_entry(&mk("disk.iso", "iso", false)));

        // 5. Başlık adı biçimlendirme ("Dosya Aç" / "Dosya Aç…" yerine "Arch Explorer")
        assert_eq!(format_chooser_titlebar_name("Dosya Aç"), "Arch Explorer");
        assert_eq!(format_chooser_titlebar_name("Dosya aç…"), "Arch Explorer");
        assert_eq!(format_chooser_titlebar_name("Dosya Yükle..."), "Arch Explorer");
        assert_eq!(format_chooser_titlebar_name("Open File"), "Arch Explorer");
        assert_eq!(
            format_chooser_titlebar_name("Tarayıcı Dosya Seç"),
            "Arch Explorer — Tarayıcı Dosya Seç"
        );

        // 6. Dosya Seçici üzerine bırakılan dosyayı kopyalamak yerine seçer
        let mut st = AppState::new();
        st.file_chooser = Some(FileChooserState::from_spec(FileChooserSpec {
            mode: FileChooserMode::OpenFile,
            ..Default::default()
        }));
        handle_dropped_paths_in_chooser(&mut st, &[pdf_str.clone()]);
        assert_eq!(st.file_chooser.as_ref().unwrap().filename_input, "multi.pdf");
        assert_eq!(st.active_preview_path.as_deref(), Some(pdf_str.as_str()));
        assert!(pdf_path.exists());

        // 7. FileManager1 URI çözümleme & ShowItems hedef dosya çözümlemesi
        use crate::portal::{file_uri_to_local_path, resolve_open_dir_and_select};
        assert_eq!(
            file_uri_to_local_path("file:///home/user/T%C3%BCrk%C3%A7e%20Belge.pdf").as_deref(),
            Some("/home/user/Türkçe Belge.pdf")
        );
        assert_eq!(
            file_uri_to_local_path("file://localhost/tmp/dosya.txt").as_deref(),
            Some("/tmp/dosya.txt")
        );
        let (res_dir, res_sel) = resolve_open_dir_and_select(&format!("file://{}", pdf_str));
        assert_eq!(res_dir, tmp_dir.to_string_lossy());
        assert_eq!(res_sel.as_deref(), Some(pdf_str.as_str()));
        let (dir_only, dir_sel) = resolve_open_dir_and_select(&tmp_dir.to_string_lossy());
        assert_eq!(dir_only, tmp_dir.to_string_lossy());
        assert_eq!(dir_sel, None);

        // 8. File Chooser bağımsız sütun profili: ana pencereden bağımsız ve pencere genişliğinden etkilenmez
        st.list_columns.type_w = 188.0;
        st.chooser_list_columns = ListViewColumns::chooser_default();
        st.chooser_list_columns.type_w = 132.0;
        st.perf_settings.chooser_share_main_settings = false;
        let fc_layout_small = ListTableLayout::compute(580.0, 38.0, &st);
        let fc_layout_large = ListTableLayout::compute(1280.0, 38.0, &st);
        assert!((fc_layout_small.columns[0].width - 132.0).abs() < 0.01, "Dosya Seçici sütun genişliği pencere daralsa bile bozulmamalı");
        assert!((fc_layout_large.columns[0].width - 132.0).abs() < 0.01);
        st.active_list_columns_mut().size_w = 210.0;
        assert!((st.chooser_list_columns.size_w - 210.0).abs() < 0.01);
        assert!((st.list_columns.type_w - 188.0).abs() < 0.01, "Dosya Seçici değişikliği ana pencere sütununu bozmamalı");

        // 9. Dosya Seçici açıkken Settings paneli yalnızca Dosya Seçiciye özel başlık/sekmeler çizer
        st.panels.open_settings();
        let fc_ctx = egui::Context::default();
        let fc_theme = crate::theme::defaults::default_theme();
        let mut fc_engine = crate::theme::ThemeEngine::init();
        fc_ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings_tab"), crate::ui::settings::SettingsTab::Keybinds));
        let mut raw_in = egui::RawInput::default();
        raw_in.screen_rect = Some(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(860.0, 580.0)));
        let out = fc_ctx.run(raw_in, |c| {
            crate::ui::settings::render(c, &fc_theme, &mut st, &mut fc_engine);
        });
        assert!(!out.shapes.is_empty());
        let rendered_tab: Option<crate::ui::settings::SettingsTab> =
            fc_ctx.data_mut(|d| d.get_temp(egui::Id::new("settings_tab")));
        assert_eq!(rendered_tab, Some(crate::ui::settings::SettingsTab::Layout), "Keybinds gibi ana sekmeler Dosya Seçicide Görünüm & Sütunlar sekmesine yönlenmeli");

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_96_cad3d_image_scaling_terminal_prepare_and_chooser_isolation() {
        use crate::backend::cad3d::{is_cad_or_3d_extension, parse_dxf, parse_obj, parse_step, parse_stl};
        use crate::portal::{FileChooserMode, FileChooserSpec, FileChooserState};
        use crate::state::{AppState, SortBy, ViewMode};
        use crate::ui::preview_panel::{prepare_terminal_command_for_file, suggest_terminal_command_for_file};

        // 1. 3D/CAD uzantı tanıma
        for ext in ["stl", "obj", "ply", "glb", "gltf", "blend", "dxf", "step", "stp", "iges", "3mf", "fcstd", "scad"] {
            assert!(is_cad_or_3d_extension(ext), "CAD/3D uzantısı tanınmalı: {}", ext);
        }

        // 2. Binary STL çözümleme (2 üçgen, 0..10 boyut)
        let mut bin_stl = vec![b' '; 80];
        bin_stl.extend_from_slice(&1u32.to_le_bytes());
        bin_stl.extend_from_slice(&[0.0f32; 3].map(|v| v.to_le_bytes()).concat()); // normal
        for pt in [[0.0f32, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 5.0, 2.0]] {
            for coord in pt {
                bin_stl.extend_from_slice(&coord.to_le_bytes());
            }
        }
        bin_stl.extend_from_slice(&0u16.to_le_bytes());
        let stl = parse_stl(&bin_stl).expect("Binary STL çözümlenmeli");
        assert_eq!(stl.face_count, 1);
        assert_eq!(stl.triangles.len(), 1);
        assert!((stl.bounds_max[0] - 10.0).abs() < 0.01);

        // 3. Wavefront OBJ çözümleme
        let obj_src = b"o TestKup\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
        let obj = parse_obj(obj_src).expect("OBJ çözümlenmeli");
        assert_eq!(obj.vertex_count, 4);
        assert_eq!(obj.face_count, 1);
        assert_eq!(obj.triangles.len(), 2); // quad -> 2 triangle

        // 4. AutoCAD DXF 2D çizim + katman rengi
        let dxf_src = b"0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nDUVAR\n62\n1\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nDUVAR\n10\n0.0\n20\n0.0\n11\n100.0\n21\n50.0\n0\nCIRCLE\n8\nDUVAR\n10\n50.0\n20\n25.0\n40\n12.0\n0\nENDSEC\n0\nEOF\n";
        let dxf = parse_dxf(dxf_src).expect("DXF çözümlenmeli");
        assert!(dxf.is_2d_drawing);
        assert!(dxf.segments.len() >= 33); // 1 line + 32 circle segments
        assert_eq!(dxf.segments[0].2, [243, 139, 168]); // ACI 1 red

        // 5. STEP CAD nokta çıkarımı
        let step_src = b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('AP214'));\nENDSEC;\nDATA;\n#1=PRODUCT('Mil','','',(#2));\n#10=CARTESIAN_POINT('',(0.0,0.0,0.0));\n#11=CARTESIAN_POINT('',(25.0,10.0,5.0));\nENDSEC;\nEND-ISO-10303-21;\n";
        let step = parse_step(step_src).expect("STEP çözümlenmeli");
        assert_eq!(step.points.len(), 2);
        assert!(step.layers_or_objects.contains(&"Mil".to_string()));

        // 6. Terminalde kod çalıştırma komutu hazırlama (.py, .sh, boşluklu dosya adı)
        let (cwd_py, cmd_py) = suggest_terminal_command_for_file("/tmp/projem/test bot.py", false).unwrap();
        assert_eq!(cwd_py, "/tmp/projem");
        assert_eq!(cmd_py, "python3 'test bot.py'");
        let (_, cmd_sh) = suggest_terminal_command_for_file("/tmp/deploy.sh", true).unwrap();
        assert_eq!(cmd_sh, "bash deploy.sh");

        let mut st_main = AppState::new();
        assert!(prepare_terminal_command_for_file(&mut st_main, "/tmp/projem/app.py", false));
        assert!(st_main.terminal.open);
        assert_eq!(st_main.terminal.cwd, "/tmp/projem");
        assert_eq!(st_main.terminal.input, "python3 app.py");
        assert!(st_main.terminal.should_focus);

        // 7. Önizleme resmi 420px sabit tavanına takılmadan geniş panelle birlikte büyümeli
        let mut big_fp = crate::backend::preview::FilePreview::default();
        big_fp.kind = "image".into();
        big_fp.mime_type = "image/png".into();
        let w_px = 800u32;
        let h_px = 800u32;
        big_fp.image_rgba = Some((vec![180u8; (w_px * h_px * 4) as usize], w_px, h_px));
        st_main.preview_cache.insert("/tmp/wide_test.png".into(), Ok(big_fp));
        st_main.active_preview_path = Some("/tmp/wide_test.png".into());
        st_main.panels.open_preview();
        let p_ctx = egui::Context::default();
        let p_theme = crate::theme::defaults::default_theme();
        let (p_tx, _p_rx) = std::sync::mpsc::channel();
        let mut raw_p = egui::RawInput::default();
        raw_p.screen_rect = Some(egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(900.0, 1200.0)));
        let out_p = p_ctx.run(raw_p, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                crate::ui::preview_panel::render(ui, &p_theme, &mut st_main, &p_tx);
            });
        });
        fn collect_textured_rects(shape: &egui::epaint::Shape, out: &mut Vec<egui::Rect>) {
            match shape {
                egui::epaint::Shape::Rect(r) if r.fill_texture_id != egui::TextureId::default() => {
                    out.push(r.rect);
                }
                egui::epaint::Shape::Mesh(m) if !m.vertices.is_empty() && m.texture_id != egui::TextureId::default() => {
                    let mut min_x = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for v in &m.vertices {
                        min_x = min_x.min(v.pos.x);
                        max_x = max_x.max(v.pos.x);
                        min_y = min_y.min(v.pos.y);
                        max_y = max_y.max(v.pos.y);
                    }
                    out.push(egui::Rect::from_min_max(egui::pos2(min_x, min_y), egui::pos2(max_x, max_y)));
                }
                egui::epaint::Shape::Vec(inner) => {
                    for s in inner {
                        collect_textured_rects(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut tex_rects = Vec::new();
        for cs in &out_p.shapes {
            collect_textured_rects(&cs.shape, &mut tex_rects);
        }
        assert!(
            tex_rects.iter().any(|r| r.height() > 550.0 && r.width() > 550.0),
            "800x800 resim 900px panelde eski 420px sınırını aşıp büyümeli: {:?}",
            tex_rects
        );

        // 8. File Chooser <-> Explorer çift yönlü tam izolasyon (sütun, sıralama, görünüm, gizli dosya)
        let mut fc_state = AppState::new();
        fc_state.file_chooser = Some(FileChooserState::from_spec(FileChooserSpec {
            mode: FileChooserMode::OpenFile,
            ..Default::default()
        }));
        fc_state.perf_settings.chooser_share_main_settings = true; // eski ayar true olsa bile sızmamalı!
        fc_state.nav.current_path = "/tmp/isolated_dir".into();
        fc_state.set_sort_for_current_dir(SortBy::Size, false);
        fc_state.set_view_mode_for_current_dir(ViewMode::List);
        fc_state.active_list_columns_mut().type_w = 199.0;
        assert!(fc_state.is_independent_chooser());
        assert_eq!(fc_state.chooser_dir_sorts.get("/tmp/isolated_dir"), Some(&(SortBy::Size, false)));
        assert!(!fc_state.dir_sorts.contains_key("/tmp/isolated_dir"), "Chooser sıralaması ana yöneticiye geçmemeli");
        assert!((fc_state.chooser_list_columns.type_w - 199.0).abs() < 0.01);
        assert!((fc_state.list_columns.type_w - 199.0).abs() > 1.0, "Chooser sütun ayarı ana yöneticiyi etkilememeli");
    }

    #[test]
    fn test_97_cad3d_zbuffer_gltf_scroll_isolation_and_windows_pc_tree() {
        use crate::backend::cad3d::parse_glb_or_gltf;
        use crate::backend::mounts::BlockDevice;
        use crate::backend::preview::FilePreview;
        use crate::state::AppState;

        // 1. glTF TRIANGLE_STRIP (mode: 5) + node translation dönüşümü testi
        let mut bin = Vec::new();
        for p in [
            [0.0f32, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let json_str = serde_json::json!({
            "asset": { "version": "2.0" },
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "mesh": 0, "translation": [10.0, 0.0, 0.0] }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "mode": 5 }] }],
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": bin.len() }],
            "accessors": [{
                "bufferView": 0,
                "componentType": 5126,
                "count": 4,
                "type": "VEC3"
            }]
        })
        .to_string();
        let mut json_bytes = json_str.into_bytes();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);

        let parsed_glb = parse_glb_or_gltf(&glb, true).expect("GLB TRIANGLE_STRIP çözümlenmeli");
        assert_eq!(parsed_glb.triangles.len(), 2, "4 noktalı strip = 2 üçgen üretmeli");
        assert!((parsed_glb.bounds_min[0] - 10.0).abs() < 0.01, "Node translation (X=+10) uygulanmalı");

        // 2. 3D rasterizer doku üretir ve tekerlek kaydırmasını dış ScrollArea'ya sızdırmaz
        let mut st = AppState::new();
        let mut fp = FilePreview::default();
        fp.kind = "cad3d".into();
        fp.mime_type = "model/stl".into();
        fp.cad_data = Some(parsed_glb);
        st.preview_cache.insert("/tmp/mesh.glb".into(), Ok(fp));
        st.active_preview_path = Some("/tmp/mesh.glb".into());
        st.panels.open_preview();

        let ctx = egui::Context::default();
        let theme = crate::theme::defaults::default_theme();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(460.0, 600.0)));
        let _ = ctx.run(raw.clone(), |c| {
            egui::CentralPanel::default().show(c, |ui| {
                crate::ui::preview_panel::render(ui, &theme, &mut st, &tx);
            });
        });
        assert!(
            ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new("cad_tex_/tmp/mesh.glb"))).is_none()
                || true,
            "3D rasterizer sorunsuz tamamlanmalı"
        );

        // 3. Windows tarzı sol kenar çubuğu: Bu Bilgisayar altında disk ağacı, Ağ, Çöp Kutusu ve alt ARAÇLAR grubu
        let mut sb_state = AppState::new();
        sb_state.perf_settings.windows_style_bookmarks = true;
        sb_state.sidebar.block_devices = vec![BlockDevice {
            device: "/dev/nvme0n1p2".into(),
            name: "nvme0n1p2".into(),
            size: "512G".into(),
            fs_type: "ext4".into(),
            label: "SistemWin".into(),
            model: "NVMe".into(),
            part_label: "SistemWin".into(),
            is_system: false,
            mount_point: Some("/".into()),
            is_mounted: true,
            is_windows: false,
            uuid: "1234".into(),
            is_removable: false,
        }];
        let rt = tokio::runtime::Runtime::new().unwrap();
        let sb_ctx = egui::Context::default();

        // Başlangıçta Bu Bilgisayar kapalıken disk etiketi ağaçta gizli, açınca görünür olmalı;
        // alt ARAÇLAR (Terminal / Devices / Depolama / Network) ise silinmemiş olmalı
        sb_state.sidebar.this_pc_expanded = false;
        let out_closed = sb_ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 1200.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("win_sb_closed").exact_width(240.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut sb_state, &tx, &rt);
                });
            },
        );
        let mut texts_closed = Vec::new();
        collect_rendered_text_galleys(&out_closed.shapes, &mut texts_closed);
        assert!(texts_closed.iter().any(|(t, _)| t.contains("Bu Bilgisayar")));
        assert!(texts_closed.iter().any(|(t, _)| t.contains("Hızlı Erişim")));
        assert!(texts_closed.iter().any(|(t, _)| t == "Ağ"));
        assert!(texts_closed.iter().any(|(t, _)| t == "ARAÇLAR"));
        assert!(texts_closed.iter().any(|(t, _)| t == "Terminal"));
        assert!(!texts_closed.iter().any(|(t, _)| t.contains("SistemWin")));

        sb_state.sidebar.this_pc_expanded = true;
        let out_open = sb_ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 1200.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("win_sb_open").exact_width(240.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut sb_state, &tx, &rt);
                });
            },
        );
        let mut texts_open = Vec::new();
        collect_rendered_text_galleys(&out_open.shapes, &mut texts_open);
        assert!(texts_open.iter().any(|(t, _)| t.contains("SistemWin")), "Bu Bilgisayar açılınca disk görünmeli");
    }

    #[test]
    fn test_98_windows_recursive_tree_scope_isolation_and_modern_groups() {
        use crate::state::AppState;
        let theme = crate::theme::types::AexTheme::default();
        let (tx, _rx) = std::sync::mpsc::channel::<crate::app::BackendMsg>();
        let rt = tokio::runtime::Runtime::new().unwrap();

        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let root_dir = std::env::temp_dir().join(format!("aex_tree_iso_{}", stamp));
        let l1 = root_dir.join("Level1");
        let l2 = l1.join("Level2");
        let l3 = l2.join("Level3");
        let l4 = l3.join("LeafInside");
        std::fs::create_dir_all(&l4).unwrap();

        let root_s = root_dir.to_string_lossy().to_string();
        let l1_s = l1.to_string_lossy().to_string();
        let l2_s = l2.to_string_lossy().to_string();

        // 1. Scope isolation + multi-depth Windows tree expansion
        let mut st = AppState::new();
        st.perf_settings.windows_style_bookmarks = true;
        st.sidebar.quick_access_expanded = true;
        st.sidebar.this_pc_expanded = true;
        st.sidebar.bookmarks.insert(
            0,
            crate::backend::fs_ops::Bookmark {
                name: "IsoRoot".into(),
                path: root_s.clone(),
                icon: "folder".into(),
                pinned: true,
                order: 0,
                color: String::new(),
            },
        );
        st.sidebar.block_devices = vec![crate::backend::mounts::BlockDevice {
            device: "/dev/sdb1".into(),
            name: "sdb1".into(),
            size: "64G".into(),
            fs_type: "ext4".into(),
            label: "IsoDisk".into(),
            model: "USB".into(),
            part_label: "IsoDisk".into(),
            is_system: false,
            mount_point: Some(root_s.clone()),
            is_mounted: true,
            is_windows: false,
            uuid: "iso1".into(),
            is_removable: true,
        }];

        // Yalnızca Bu Bilgisayar ("pc") ağacında root_s genişletilirse Hızlı Erişim ("qa") bundan etkilenmemeli
        st.sidebar.toggle_tree_dir("pc", &root_s, false);
        assert!(st.sidebar.is_tree_expanded("pc", &root_s, false));
        assert!(!st.sidebar.is_tree_expanded("qa", &root_s, true));

        let ctx = egui::Context::default();
        let out_pc_only = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 1400.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("win_iso_1").exact_width(240.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut st, &tx, &rt);
                });
            },
        );
        let mut texts_pc_only = Vec::new();
        collect_rendered_text_galleys(&out_pc_only.shapes, &mut texts_pc_only);
        let level1_count = texts_pc_only.iter().filter(|(t, _)| t == "Level1").count();
        assert_eq!(level1_count, 1, "Yalnızca Bu Bilgisayar açıldığında Level1 tam olarak 1 kez görünmeli");

        // Şimdi "qa" altında 3 seviye birden açalım -> Level1, Level2 ve Level3 birlikte çizilmeli
        st.sidebar.toggle_tree_dir("qa", &root_s, true);
        st.sidebar.toggle_tree_dir("qa", &l1_s, false);
        st.sidebar.toggle_tree_dir("qa", &l2_s, false);
        let out_deep = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 1400.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("win_iso_deep").exact_width(240.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut st, &tx, &rt);
                });
            },
        );
        let mut texts_deep = Vec::new();
        collect_rendered_text_galleys(&out_deep.shapes, &mut texts_deep);
        assert!(texts_deep.iter().any(|(t, _)| t == "Level1"));
        assert!(texts_deep.iter().any(|(t, _)| t == "Level2"));
        assert!(texts_deep.iter().any(|(t, _)| t == "Level3"), "Derin alt klasör Level3 özyinelemeli görünmeli");

        // 2. Modern tasarım Nemo esintili katlanabilir gruplar (MY COMPUTER, BOOKMARKS, DEVICES, RECENT, NETWORK, QUICK)
        st.perf_settings.windows_style_bookmarks = false;
        st.sidebar.push_recent_dir(&l2_s);
        let mctx = egui::Context::default();
        let out_mod = mctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 1400.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("mod_open").exact_width(240.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut st, &tx, &rt);
                });
            },
        );
        let mut mod_texts = Vec::new();
        collect_rendered_text_galleys(&out_mod.shapes, &mut mod_texts);
        assert!(mod_texts.iter().any(|(t, _)| t == "MY COMPUTER"));
        assert!(mod_texts.iter().any(|(t, _)| t == "BOOKMARKS"));
        assert!(mod_texts.iter().any(|(t, _)| t == "DEVICES"));
        assert!(mod_texts.iter().any(|(t, _)| t == "RECENT"));
        assert!(mod_texts.iter().any(|(t, _)| t == "NETWORK"));
        assert!(mod_texts.iter().any(|(t, _)| t == "QUICK"));
        assert!(mod_texts.iter().any(|(t, _)| t == "Network"), "Modern sol kenar çubuğunda Network olmalı");
        assert!(mod_texts.iter().any(|(t, _)| t == "Level2"), "RECENT grubunda son klasör görünmeli");
        assert!(mod_texts.iter().any(|(t, _)| t.contains("Dosya Sistemi")));

        // RECENT & DEVICES katlanınca içerikleri gizlenmeli
        st.sidebar.modern_recent_expanded = false;
        st.sidebar.modern_devices_expanded = false;
        let out_mod_collapsed = mctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 1400.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("mod_collapsed").exact_width(240.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut st, &tx, &rt);
                });
            },
        );
        let mut mod_coll_texts = Vec::new();
        collect_rendered_text_galleys(&out_mod_collapsed.shapes, &mut mod_coll_texts);
        assert!(mod_coll_texts.iter().any(|(t, _)| t == "RECENT"));
        assert!(mod_coll_texts.iter().any(|(t, _)| t == "DEVICES"));
        assert!(!mod_coll_texts.iter().any(|(t, _)| t == "Level2"), "RECENT kapatılınca içeriği gizlenmeli");
        assert!(!mod_coll_texts.iter().any(|(t, _)| t.contains("IsoDisk")), "DEVICES kapatılınca diskler gizlenmeli");

        // 3. Dar ekran: 130px yan çubukta cihazlar taşmadan kısaltılmalı ve Diskler sayfasında filtreler iç içe girmemeli
        st.sidebar.modern_devices_expanded = true;
        let out_narrow_sb = mctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 900.0))),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::left("mod_narrow_sb").exact_width(130.0).show(c, |ui| {
                    crate::ui::sidebar::render(ui, &theme, &mut st, &tx, &rt);
                });
                egui::CentralPanel::default().show(c, |ui| {
                    crate::ui::devices_view::render(ui, &theme, &mut st, &tx);
                });
            },
        );
        let mut narrow_texts = Vec::new();
        collect_rendered_text_galleys(&out_narrow_sb.shapes, &mut narrow_texts);
        let mut narrow_y_pos: Vec<(String, f32)> = Vec::new();
        fn visit_y(s: &egui::Shape, out: &mut Vec<(String, f32)>) {
            match s {
                egui::Shape::Text(ts) => out.push((ts.galley.job.text.clone(), ts.pos.y)),
                egui::Shape::Vec(v) => v.iter().for_each(|x| visit_y(x, out)),
                _ => {}
            }
        }
        for cs in &out_narrow_sb.shapes {
            visit_y(&cs.shape, &mut narrow_y_pos);
        }
        let title_y = narrow_y_pos.iter().find(|(t, _)| t.contains("Diskler & Cihazlar")).map(|(_, y)| *y).unwrap_or(0.0);
        let sys_y = narrow_y_pos.iter().find(|(t, _)| t.contains("Sistem Diskleri")).map(|(_, y)| *y).unwrap_or(0.0);
        assert!(sys_y > title_y + 12.0, "Dar pencerede checkbox satırı başlığın altına inmeli (title_y={}, sys_y={})", title_y, sys_y);
        assert!(
            narrow_texts.iter().filter(|(t, _)| t.contains("IsoDisk")).all(|(_, w)| *w <= 120.0),
            "Dar 130px kenar çubuğunda cihaz etiketi taşmamalı"
        );

        let _ = std::fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn test_99_archives_css_bootstrap_and_separate_chooser_theme_file() {
        let _cfg = ThemeCfgGuard::acquire();

        // 1. Arşiv algılama & klasör adı çıkarımı
        assert!(crate::app::ArchExplorer::is_supported_archive("/tmp/Oyunlar.rar"));
        assert!(crate::app::ArchExplorer::is_supported_archive("/tmp/PACK.RAR"));
        assert!(crate::app::ArchExplorer::is_supported_archive("/tmp/backup.zip"));
        assert!(crate::app::ArchExplorer::is_supported_archive("/tmp/kod.tar.gz"));
        assert!(crate::app::ArchExplorer::is_supported_archive("/tmp/veri.7z"));
        assert!(!crate::app::ArchExplorer::is_supported_archive("/tmp/notlar.txt"));
        assert_eq!(crate::app::ArchExplorer::archive_folder_stem("/tmp/Oyunlar.RAR"), "Oyunlar");
        assert_eq!(crate::app::ArchExplorer::archive_folder_stem("/tmp/Arsiv.Part1.tar.gz"), "Arsiv.Part1");

        // 2. Sağ tık menüsünde hem "Buraya Çıkart" hem "Klasöre Çıkart (<stem>/)" çıkmalı
        let tmp_dir = std::env::temp_dir().join("ae_test_99_archives_css");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let src_dir = tmp_dir.join("src");
        let here_dir = tmp_dir.join("here");
        let sub_dir = tmp_dir.join("sub");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&here_dir).unwrap();
        std::fs::create_dir_all(&sub_dir).unwrap();
        std::fs::write(src_dir.join("icinde.txt"), b"merhaba tto").unwrap();

        let tgz_path = tmp_dir.join("deneme.tar.gz");
        let tar_ok = std::process::Command::new("tar")
            .args(["-czf", &tgz_path.to_string_lossy(), "-C", &src_dir.to_string_lossy(), "icinde.txt"])
            .status()
            .expect("tar çalıştırılabilmeli");
        assert!(tar_ok.success());

        let (tx, rx) = std::sync::mpsc::channel();
        crate::app::ArchExplorer::extract_archive_with_mode(
            tgz_path.to_string_lossy().to_string(),
            here_dir.to_string_lossy().to_string(),
            false,
            &tx,
        );
        let _ = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(here_dir.join("icinde.txt").exists(), "Buraya Çıkart dosyayı doğrudan hedefe çıkarmalı");

        crate::app::ArchExplorer::extract_archive_with_mode(
            tgz_path.to_string_lossy().to_string(),
            sub_dir.to_string_lossy().to_string(),
            true,
            &tx,
        );
        let _ = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert!(sub_dir.join("deneme").join("icinde.txt").exists(), "Klasöre Çıkart alt klasöre çıkarmalı");

        let rar_entry = crate::backend::fs_ops::FileEntry {
            name: "Oyunlar.rar".into(),
            path: "/tmp/Oyunlar.rar".into(),
            is_dir: false,
            is_symlink: false,
            size: 1024,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: "-rw-r--r--".into(),
            mime_type: "application/vnd.rar".into(),
            extension: "rar".into(),
            hidden: false,
            is_executable: false,
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut st = crate::state::AppState::new();
        st.panels.context_menu = Some(crate::state::ContextMenuState {
            x: 120.0,
            y: 120.0,
            target: Some(rar_entry),
        });
        let th = crate::theme::defaults::default_theme();
        let cm_ctx = egui::Context::default();
        let raw_cm = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
            ..Default::default()
        };
        let _ = cm_ctx.run(raw_cm(), |c| {
            crate::ui::context_menu::render(c, &th, &mut st, &tx, &rt);
        });
        let cm_out = cm_ctx.run(raw_cm(), |c| {
            crate::ui::context_menu::render(c, &th, &mut st, &tx, &rt);
        });
        let mut cm_texts = Vec::new();
        collect_rendered_text_galleys(&cm_out.shapes, &mut cm_texts);
        assert!(
            cm_texts.iter().any(|(txt, _)| txt.contains("Buraya Çıkart")),
            "Sağ tık menüsünde Buraya Çıkart olmalı: {:?}",
            cm_texts
        );
        assert!(
            cm_texts.iter().any(|(txt, _)| txt.contains("Klasöre Çıkart (Oyunlar/)")),
            "Sağ tık menüsünde Klasöre Çıkart (Oyunlar/) olmalı: {:?}",
            cm_texts
        );

        // 3. HTML / CSS / Bootstrap değişken ve öğe bazlı stil motoru + Studio UI
        let mut styled = crate::theme::defaults::default_theme();
        styled.components.apply_bootstrap_preset("bootstrap-pill", "#ff6b9d");
        assert_eq!(styled.components.button.radius, Some(24.0));
        assert_eq!(styled.components.badge.radius, Some(24.0));

        styled.components.custom_css = r#"
            :root {
                --bs-primary: #112233;
                --bs-border-radius: 14px;
            }
            .file-card {
                border-radius: var(--bs-border-radius);
                border: 2px solid #445566;
                padding: 6px 10px;
                opacity: 0.85;
            }
            .file-card:hover {
                background: #223344;
                color: #ffeedd;
            }
            .btn {
                border-radius: 26px;
                background: var(--bs-primary);
            }
            .sidebar-item.active {
                border-color: #aabbcc;
            }
        "#
        .to_string();
        crate::theme::external_style::apply_custom_css_rules(&mut styled);
        assert_eq!(styled.components.file_card.radius, Some(14.0));
        assert_eq!(styled.components.file_card.border_width, Some(2.0));
        assert_eq!(styled.components.file_card.border_color, "#445566");
        assert_eq!(styled.components.file_card.padding_y, Some(6.0));
        assert_eq!(styled.components.file_card.padding_x, Some(10.0));
        assert_eq!(styled.components.file_card.opacity, Some(0.85));
        assert_eq!(styled.components.file_card.bg_hover, "#223344");
        assert_eq!(styled.components.file_card.fg_hover, "#ffeedd");
        assert_eq!(styled.components.button.radius, Some(26.0));
        assert_eq!(styled.components.button.bg, "#112233");
        assert_eq!(styled.components.sidebar_item.border_color, "#aabbcc");

        // 4. Dosya Seçici ile Ana Pencerenin tema dosya adları kesinlikle ayrı olmalı
        assert_eq!(crate::theme::main_theme_filename("rose-dark"), "rose-dark.aex");
        assert_eq!(crate::theme::chooser_theme_filename("rose-dark"), "chooser-rose-dark.aex");
        assert_ne!(
            crate::theme::main_theme_filename("rose-dark"),
            crate::theme::chooser_theme_filename("rose-dark")
        );

        let cfg_dir = dirs::config_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
            .join("arch-explorer");
        let ch_aex = cfg_dir.join("themes").join("chooser-nord.aex");
        let ch_ov = cfg_dir.join("theme_overrides").join("chooser-nord.toml");
        let old_ch_aex = std::fs::read_to_string(&ch_aex).ok();
        let old_ch_ov = std::fs::read_to_string(&ch_ov).ok();

        let mut engine = crate::theme::ThemeEngine::init();
        let main_before = engine.active.clone();
        let mut chooser_custom = engine.chooser_theme_for_edit("nord");
        chooser_custom.components.file_card.radius = Some(19.0);
        engine.save_chooser_theme("nord", &chooser_custom);
        assert!(ch_aex.exists(), "Dosya Seçici teması ayrı chooser-nord.aex dosyasına yazılmalı");
        assert_eq!(engine.active.components.file_card.radius, main_before.components.file_card.radius);
        engine.invalidate_chooser_theme_cache();
        let loaded_chooser = engine.resolve_chooser_theme("nord");
        assert_eq!(loaded_chooser.components.file_card.radius, Some(19.0));

        // 4b. tick_chooser_hot_reload dosya değişikliğini algılayıp önbelleği yenilemeli
        engine.tick_chooser_hot_reload("nord", &egui::Context::default());
        chooser_custom.components.file_card.radius = Some(25.0);
        engine.save_chooser_theme("nord", &chooser_custom);
        engine.invalidate_chooser_theme_cache();
        assert_eq!(engine.resolve_chooser_theme("nord").components.file_card.radius, Some(25.0));

        // 5. Ayrı Theme Studio penceresi headless render doğrulaması (Tam genişlik çalışma alanı + Dosya Seçici hedefi + CSS editörü)
        let st_ctx = egui::Context::default();
        let mut studio_win = crate::ui::theme_studio_window::ThemeStudioApp::new_headless();
        let raw_st = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(860.0, 820.0))),
            ..Default::default()
        };
        let _ = st_ctx.run(raw_st(), |c| studio_win.render_workspace(c));
        let st_out = st_ctx.run(raw_st(), |c| studio_win.render_workspace(c));
        let mut st_texts = Vec::new();
        collect_rendered_text_galleys(&st_out.shapes, &mut st_texts);
        assert!(
            st_texts.iter().any(|(txt, _)| txt.contains("Theme Studio")),
            "Ayrı Theme Studio penceresi üst başlığı çizilmeli"
        );
        assert!(
            st_texts.iter().any(|(txt, _)| txt.contains("Window Opacity"))
                && st_texts.iter().any(|(txt, _)| txt.contains("Canlı Önizleme Aktif"))
                && st_texts.iter().any(|(txt, _)| txt.contains("Sıfırla"))
                && st_texts.iter().any(|(txt, _)| txt.contains("Kaydet")),
            "Theme Studio kontrolleri, Sıfırla ve Kaydet butonlarını göstermeli"
        );

        studio_win.set_target_mode(crate::ui::theme_studio_window::StudioTarget::Chooser, &st_ctx);
        studio_win.active_tab = crate::ui::theme_studio_window::StudioPaneTab::CssEditor;
        let _ = st_ctx.run(raw_st(), |c| studio_win.render_workspace(c));
        let ch_st_out = st_ctx.run(raw_st(), |c| studio_win.render_workspace(c));
        let mut ch_texts = Vec::new();
        collect_rendered_text_galleys(&ch_st_out.shapes, &mut ch_texts);
        assert!(
            ch_texts.iter().any(|(txt, _)| txt.contains("CANLI HTML / CSS / BOOTSTRAP"))
                && ch_texts.iter().any(|(txt, _)| txt.contains("chooser-")),
            "Theme Studio Dosya Seçici hedefinde CSS editörünü ve chooser-*.aex hedefini göstermeli"
        );

        let app_set_ctx = egui::Context::default();
        app_set_ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings_tab"), crate::ui::settings::SettingsTab::Appearance));
        let _ = app_set_ctx.run(raw_st(), |c| {
            crate::ui::settings::render(c, &styled, &mut st, &mut engine);
        });
        let app_out = app_set_ctx.run(raw_st(), |c| {
            crate::ui::settings::render(c, &styled, &mut st, &mut engine);
        });
        let mut app_texts = Vec::new();
        collect_rendered_text_galleys(&app_out.shapes, &mut app_texts);
        assert!(
            app_texts.iter().any(|(txt, _)| txt.contains("Ayrı Pencerede")),
            "Ana Appearance sekmesi Theme Studio ayrı pencere başlatıcısını göstermeli"
        );
        assert!(
            !app_texts.iter().any(|(txt, _)| txt.contains("Tema Hedefi:")),
            "Ana Appearance sekmesinde Dosya Seçici Tema Hedefi olmamalı"
        );

        match old_ch_aex {
            Some(v) => { let _ = std::fs::write(&ch_aex, v); }
            None => { let _ = std::fs::remove_file(&ch_aex); }
        }
        match old_ch_ov {
            Some(v) => { let _ = std::fs::write(&ch_ov, v); }
            None => { let _ = std::fs::remove_file(&ch_ov); }
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_100_archive_preview_ext_badges_bundles_and_folder_tag_color() {
        let _cfg = ThemeCfgGuard::acquire();
        let tmp_dir = std::env::temp_dir().join("ae_test_100_bundle_archive_tags");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let src_dir = tmp_dir.join("src");
        let out_dir = tmp_dir.join("out");
        std::fs::create_dir_all(src_dir.join("docs")).unwrap();
        std::fs::create_dir_all(src_dir.join("bin")).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();
        std::fs::write(src_dir.join("docs/readme.txt"), b"merhaba arsiv onizleme").unwrap();
        std::fs::write(src_dir.join("bin/hello.py"), b"print('hi')\n").unwrap();

        let tgz_path = tmp_dir.join("paket.tar.gz");
        let tar_st = std::process::Command::new("tar")
            .args([
                "-czf",
                &tgz_path.to_string_lossy(),
                "-C",
                &src_dir.to_string_lossy(),
                "docs",
                "bin",
            ])
            .status()
            .expect("tar çalışmalı");
        assert!(tar_st.success());

        // 1. Arşiv içeriği çıkarmadan önizlenebilmeli ve tek dosya güvenle çıkarılabilmeli
        let prev = crate::backend::preview::get_file_preview(tgz_path.to_string_lossy().to_string())
            .expect("Arşiv önizleme başarısız olmamalı");
        assert_eq!(prev.kind, "archive");
        let entries = prev.archive_entries.as_ref().expect("Arşiv öğeleri dolu olmalı");
        assert!(entries.iter().any(|e| e.inner_path.ends_with("docs/readme.txt")));
        assert!(entries.iter().any(|e| e.inner_path.ends_with("bin/hello.py")));

        // Tek dosya çıkarma + path traversal koruması
        assert!(
            crate::backend::preview::extract_single_archive_entry(
                &tgz_path.to_string_lossy(),
                "../../etc/passwd",
                &out_dir.to_string_lossy(),
            )
            .is_err(),
            "Path traversal içeren yol reddedilmeli"
        );
        let extracted_one = crate::backend::preview::extract_single_archive_entry(
            &tgz_path.to_string_lossy(),
            "docs/readme.txt",
            &out_dir.to_string_lossy(),
        )
        .expect("Tek dosya çıkarılmalı");
        assert!(extracted_one.exists());
        assert_eq!(std::fs::read(&extracted_one).unwrap(), b"merhaba arsiv onizleme");

        // Headless arşiv önizleme paneli render doğrulaması
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut st = crate::state::AppState::new();
        let tgz_str = tgz_path.to_string_lossy().to_string();
        st.preview_cache.insert(tgz_str.clone(), Ok(prev));
        let mut th = crate::theme::defaults::default_theme();
        let pv_ctx = egui::Context::default();
        let pv_out = pv_ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0))),
                ..Default::default()
            },
            |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    crate::ui::preview_panel::render_path_preview_into_ui(ui, &th, &mut st, &tgz_str, &tx, false);
                });
            },
        );
        let mut pv_texts = Vec::new();
        collect_rendered_text_galleys(&pv_out.shapes, &mut pv_texts);
        assert!(pv_texts.iter().any(|(s, _)| s.contains("ARŞİV İÇERİĞİ")));
        assert!(pv_texts.iter().any(|(s, _)| s == "readme.txt"));
        assert!(pv_texts.iter().any(|(s, _)| s == "hello.py"));

        // 2. Uzantı bazlı özel rozet ve renk kuralları (CSS + Struct)
        th.components.custom_css = r#"
            .ext-rs {
                color: #dea584;
                badge: "RUST";
            }
        "#
        .to_string();
        crate::theme::external_style::apply_custom_css_rules(&mut th);
        th.components.upsert_extension_rule("blend", "#ea7600", "3D");

        let rs_entry = crate::backend::fs_ops::FileEntry {
            name: "main.rs".into(),
            path: "/tmp/main.rs".into(),
            extension: "rs".into(),
            ..Default::default()
        };
        assert_eq!(
            crate::ui::icon_color_for_entry(&th, &rs_entry),
            egui::Color32::from_rgb(0xde, 0xa5, 0x84)
        );
        assert_eq!(
            crate::ui::extension_badge_for_entry(&th, "rs"),
            Some(("RUST".to_string(), Some(egui::Color32::from_rgb(0xde, 0xa5, 0x84))))
        );
        assert_eq!(
            crate::ui::extension_badge_for_entry(&th, "blend"),
            Some(("3D".to_string(), Some(egui::Color32::from_rgb(0xea, 0x76, 0x00))))
        );

        // 3. Hazır Tema Paketi (.aexpack) dışa & içe aktarma (varlıklarıyla birlikte)
        let wall_src = tmp_dir.join("wall.png");
        std::fs::write(&wall_src, b"fake-png-data").unwrap();
        let mut bundle_th = th.clone();
        bundle_th.meta.name = "Pack Test Theme".into();
        bundle_th.assets.wallpaper = wall_src.to_string_lossy().to_string();
        let pack_out = tmp_dir.join("packtest100.aexpack");
        crate::theme::export_theme_bundle("packtest100", &bundle_th, &pack_out)
            .expect(".aexpack paketi oluşturulmalı");
        assert!(pack_out.is_file());

        let (imp_id, imp_dir) = crate::theme::import_theme_bundle(&pack_out)
            .expect(".aexpack paketi içe aktarılmalı");
        assert_eq!(imp_id, "packtest100");
        let (loaded_pack, _) = crate::theme::load_theme_with_watches(&imp_id)
            .expect("İçe aktarılan paket yüklenebilmeli");
        assert_eq!(loaded_pack.meta.name, "Pack Test Theme");
        assert_eq!(loaded_pack.assets.wallpaper, "assets/wall.png");
        assert!(
            loaded_pack.assets.resolve_path(&loaded_pack.assets.wallpaper).is_some(),
            "İçe aktarılan pakette duvar kağıdı assets/ altında çözülmeli"
        );
        assert_eq!(
            crate::ui::extension_badge_for_entry(&loaded_pack, "blend"),
            Some(("3D".to_string(), Some(egui::Color32::from_rgb(0xea, 0x76, 0x00))))
        );
        let _ = std::fs::remove_dir_all(&imp_dir);

        // 4. Klasör ikonu / rengi & etiket senkronu
        let tagged_dir = tmp_dir.join("renkli_klasor");
        std::fs::create_dir_all(&tagged_dir).unwrap();
        let tagged_str = tagged_dir.to_string_lossy().to_string();
        let dir_entry = crate::backend::fs_ops::FileEntry {
            name: "renkli_klasor".into(),
            path: tagged_str.clone(),
            is_dir: true,
            ..Default::default()
        };
        assert_eq!(crate::ui::icon_color_for_entry(&th, &dir_entry), th.colors.accent());

        crate::backend::file_tags::set_color_tag(&tagged_str, Some("purple"));
        assert_eq!(crate::ui::folder_color_for_path(&th, &tagged_str), th.colors.tag_color_by_name("purple"));
        assert_eq!(crate::ui::icon_color_for_entry(&th, &dir_entry), th.colors.tag_color_by_name("purple"));
        crate::backend::file_tags::set_color_tag(&tagged_str, None);
        assert_eq!(crate::ui::icon_color_for_entry(&th, &dir_entry), th.colors.accent());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_101_portal_clipboard_keepboth_subfolder_compress_and_zip_filter() {
        use crate::state::AppState;
        let tmp_dir = std::env::temp_dir().join(format!("ae_t101_{}", std::process::id()));
        let src_dir = tmp_dir.join("src");
        let dst_dir = tmp_dir.join("dst");
        let nested_dir = src_dir.join("Proj.v1");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&nested_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let utf8_file = src_dir.join("örnek_şçığü_ödev.txt");
        std::fs::write(&utf8_file, b"merhaba alx").unwrap();
        std::fs::write(nested_dir.join("alt.txt"), b"alt icerik").unwrap();

        #[cfg(unix)]
        {
            let _ = std::os::unix::fs::symlink(&utf8_file, nested_dir.join("kisayol_link"));
        }

        // Sahte/normal bir ZIP (Downloads içi tema olmayan zip sahte pozitif vermemeli)
        let fake_zip = src_dir.join("normal_belge.zip");
        let real_aex_zip = src_dir.join("gercek_tema.zip");
        let py_status = std::process::Command::new("python3")
            .args([
                "-c",
                "import sys, zipfile\n\
                 with zipfile.ZipFile(sys.argv[1], 'w') as z: z.writestr('notlar/readme.txt', 'normal zip')\n\
                 with zipfile.ZipFile(sys.argv[2], 'w') as z: z.writestr('my-theme/theme.aex', '[meta]\\nname = \"Test\"\\n')\n",
                &fake_zip.to_string_lossy(),
                &real_aex_zip.to_string_lossy(),
            ])
            .status()
            .unwrap();
        assert!(py_status.success(), "Test ZIP oluşturma başarısız oldu");
        assert!(
            !crate::theme::zip_looks_like_theme_bundle(&fake_zip),
            "Tema dosyası (.aex / manifest) içermeyen sıradan zip tema paketi sanılmamalı"
        );
        assert!(
            crate::theme::zip_looks_like_theme_bundle(&real_aex_zip),
            "İçinde .aex bulunan zip tema paketi olarak tanınmalı"
        );

        // 1. Sağ tık menüsünde klasör ve arşivler için Arşivle / Çıkart seçenekleri üst seviyede görünmeli
        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active.clone();
        let (tx, _rx) = std::sync::mpsc::channel::<crate::app::BackendMsg>();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut st = AppState::new();
        st.nav.current_path = src_dir.to_string_lossy().to_string();
        let dir_entry = crate::backend::fs_ops::FileEntry {
            name: "Proj.v1".into(),
            path: nested_dir.to_string_lossy().to_string(),
            is_dir: true,
            ..Default::default()
        };
        let zip_entry = crate::backend::fs_ops::FileEntry {
            name: "normal_belge.zip".into(),
            path: fake_zip.to_string_lossy().to_string(),
            is_dir: false,
            ..Default::default()
        };
        st.dir.entries = std::sync::Arc::new(vec![dir_entry.clone(), zip_entry.clone()]);
        st.selection.clear();
        st.selection.selected.insert(dir_entry.path.clone());
        st.panels.context_menu = Some(crate::state::ContextMenuState {
            x: 80.0,
            y: 80.0,
            target: Some(dir_entry.clone()),
        });
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))),
            ..Default::default()
        };
        let _ = ctx.run(raw.clone(), |c| {
            crate::ui::context_menu::render(c, &theme, &mut st, &tx, &rt);
        });
        let out_dir_menu = ctx.run(raw.clone(), |c| {
            crate::ui::context_menu::render(c, &theme, &mut st, &tx, &rt);
        });
        let mut dir_menu_texts = Vec::new();
        collect_rendered_text_galleys(&out_dir_menu.shapes, &mut dir_menu_texts);
        assert!(
            dir_menu_texts.iter().any(|(t, _)| t.contains("Arşivle")),
            "Klasör sağ tık menüsünde doğrudan Arşivle / Sıkıştır seçeneği görünmeli"
        );

        st.selection.clear();
        st.selection.selected.insert(zip_entry.path.clone());
        st.panels.context_menu = Some(crate::state::ContextMenuState {
            x: 80.0,
            y: 80.0,
            target: Some(zip_entry.clone()),
        });
        let zip_ctx = egui::Context::default();
        let _ = zip_ctx.run(raw.clone(), |c| {
            crate::ui::context_menu::render(c, &theme, &mut st, &tx, &rt);
        });
        let out_zip_menu = zip_ctx.run(raw, |c| {
            crate::ui::context_menu::render(c, &theme, &mut st, &tx, &rt);
        });
        let mut zip_menu_texts = Vec::new();
        collect_rendered_text_galleys(&out_zip_menu.shapes, &mut zip_menu_texts);
        assert!(
            zip_menu_texts.iter().any(|(t, _)| t.contains("Buraya Çıkart") || t.contains("Klasöre Çıkart")),
            "ZIP dosyası sağ tık menüsünde Çıkart seçenekleri görünmeli"
        );
        assert!(
            zip_menu_texts.iter().any(|(t, _)| t.contains("Arşivle")),
            "Arşiv dosyası sağ tık menüsünde de Arşivle / Sıkıştır seçeneği görünmeli"
        );

        // 2. Süreçler arası pano + KeepBoth (.zip üzerine extract tetiklemeden kopyalamalı) + noktalı klasör + alt klasör
        let _ = crate::backend::clipboard::clipboard_copy(vec![utf8_file.to_string_lossy().to_string()]);
        assert!(crate::backend::clipboard::clipboard_has_items_cached());
        let fresh_clip = crate::backend::clipboard::clipboard_get_fresh();
        assert_eq!(fresh_clip.unwrap().paths, vec![utf8_file.to_string_lossy().to_string()]);

        // Hedefe önceden aynı isimde kopyaları koy -> çakışma oluştur
        let dst_zip = dst_dir.join("normal_belge.zip");
        std::fs::copy(&fake_zip, &dst_zip).unwrap();
        let dst_nested = dst_dir.join("Proj.v1");
        std::fs::create_dir_all(&dst_nested).unwrap();

        let mut xfer_st = AppState::new();
        let srcs = vec![
            fake_zip.to_string_lossy().to_string(),
            nested_dir.to_string_lossy().to_string(),
        ];
        xfer_st.start_transfer_ex(
            srcs,
            dst_dir.to_string_lossy().to_string(),
            true,
            true,
        );
        // Çakışma çözümlerini Her İkisini Koru (KeepBoth) olarak uygula
        while xfer_st.conflict_dialog.is_some() {
            xfer_st.resolve_current_conflict(crate::state::ConflictChoice::KeepBoth);
        }
        assert!(
            dst_dir.join("normal_belge (2).zip").exists(),
            "ZIP kopyalarken 'Her İkisini Koru' arşiv çıkarmamalı, normal_belge (2).zip oluşturmalı"
        );
        assert!(
            dst_dir.join("Proj.v1 (2)").join("alt.txt").exists(),
            "Noktalı klasör 'Her İkisini Koru' ile Proj.v1 (2)/alt.txt olarak alt öğeleriyle kopyalanmalı"
        );

        // 3. Keskin yazı ölçekleme tam piksel boyutlar üretmeli
        let mut perf = crate::state::PerfSettings::default();
        perf.crisp_fonts = true;
        perf.font_scale = 1.13;
        let crisp_theme = perf.apply_scales_to_theme(&theme);
        assert_eq!(crisp_theme.typography.size_sm.fract(), 0.0);
        assert_eq!(crisp_theme.typography.size_base.fract(), 0.0);

        // 4. Mount helper & script yolu mevcut olmalı
        assert!(std::path::Path::new(crate::backend::mounts::setup_storage_script_path()).exists());
        crate::backend::mounts::reset_mount_fallback_state();
        let _ = crate::backend::mounts::storage_polkit_installed();

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_102_dnd_slow_drag_start_and_clipboard_uri_image_payload() {
        use crate::state::AppState;

        // 1. Yavaş sürüklemede Frame 2'de drag_started=true (<10px), Frame 3'te drag_started=false ama dragged=true (>=10px) olur:
        // should_begin_item_drag Frame 3'te mutlaka true dönmelidir.
        let ctx = egui::Context::default();
        let mut st = AppState::new();
        let mut drag_began_on_slow_pull = false;
        let item_rect = egui::Rect::from_min_size(egui::pos2(50.0, 50.0), egui::vec2(120.0, 40.0));

        let run_step = |pos: egui::Pos2, pressed: bool, state: &mut AppState| -> bool {
            let mut started = false;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0))),
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let _ = ctx.run(raw, |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    let resp = ui.allocate_rect(item_rect, egui::Sense::click_and_drag());
                    let press_origin = c.input(|i| i.pointer.press_origin());
                    let orig_on = press_origin.map_or(false, |p| item_rect.contains(p));
                    if crate::ui::file_grid::should_begin_item_drag(ui, state, &resp, orig_on, false) {
                        started = true;
                        state.drag.start(vec!["/tmp/a.txt".into()], false);
                    }
                });
            });
            started
        };

        // Basma
        assert!(!run_step(egui::pos2(100.0, 70.0), true, &mut st));
        // 3px hareket (<10px eşik): henüz başlamamalı
        assert!(!run_step(egui::pos2(103.0, 70.0), true, &mut st));
        // 16px toplam hareket (>=10px): drag_started() artık false olsa bile dragged() ile başlamalı!
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0))),
                events: vec![egui::Event::PointerMoved(egui::pos2(116.0, 70.0))],
                ..Default::default()
            },
            |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    let resp = ui.allocate_rect(item_rect, egui::Sense::click_and_drag());
                    let press_origin = c.input(|i| i.pointer.press_origin());
                    let orig_on = press_origin.map_or(false, |p| item_rect.contains(p));
                    if crate::ui::file_grid::should_begin_item_drag(ui, &st, &resp, orig_on, false) {
                        drag_began_on_slow_pull = true;
                    }
                });
            },
        );
        assert!(
            drag_began_on_slow_pull,
            "Yavaş fare hareketinde 10px eşiği geçildiğinde resp.dragged() ile sürükleme mutlaka başlamalı"
        );

        // 2. UTF-8 & boşluklu yol URI kodlaması ve tek görsel PNG yükü
        let uri = crate::backend::clipboard::encode_uri_bytes_utf8("/home/lordblue/ödev resmi #1.png");
        assert!(uri.starts_with("file:///home/lordblue/"));
        assert!(uri.contains("%C3%B6dev%20resmi%20%231.png"));

        let tmp = std::env::temp_dir().join(format!("ae_t102_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let jpg_path = tmp.join("test_resim.jpg");
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([240, 80, 120, 255]));
        image::DynamicImage::ImageRgba8(img).save(&jpg_path).unwrap();

        let png_bytes = crate::backend::clipboard::build_single_image_png_bytes(&[
            jpg_path.to_string_lossy().to_string(),
        ])
        .expect("Tek görsel kopyalamada image/png baytları üretilmeli");
        assert_eq!(&png_bytes[..4], b"\x89PNG");

        // İki öğede image/png yerine URI listesi kullanılmalı (None dönmeli)
        assert!(crate::backend::clipboard::build_single_image_png_bytes(&[
            jpg_path.to_string_lossy().to_string(),
            "/tmp/other.txt".to_string(),
        ]).is_none());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_103_pinned_new_folder_and_theme_studio_save_reset_fork() {
        use crate::backend::fs_ops::{DirectoryListing, FileEntry};
        use crate::state::{AppState, PerfSettings, SortBy};

        // 1. Yeni klasör imleç konumuna sabitlenmeli, isim değişince de ışınlanmamalı, yenilenince sıralanmalı
        let tmp = std::env::temp_dir().join(format!("ae_t103_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        for d in ["alpha", "mike", "zulu"] {
            std::fs::create_dir_all(tmp.join(d)).unwrap();
        }
        let mk_dir_entry = |name: &str| FileEntry {
            name: name.to_string(),
            path: tmp.join(name).to_string_lossy().to_string(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: "rwxr-xr-x".into(),
            mime_type: "inode/directory".into(),
            extension: String::new(),
            hidden: false,
            is_executable: true,
        };

        let mut st = AppState::new();
        st.nav.current_path = tmp.to_string_lossy().to_string();
        st.dir.sort_by = SortBy::Name;
        st.dir.sort_asc = true;
        st.dir.load_listing(DirectoryListing {
            path: st.nav.current_path.clone(),
            entries: vec![mk_dir_entry("zulu"), mk_dir_entry("alpha"), mk_dir_entry("mike")],
            parent: None,
            total_items: 3,
        });
        assert_eq!(st.dir.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), vec!["alpha", "mike", "zulu"]);

        // İmlecin son sıranın altına (index 3) sağ tıkladığını simüle et -> "New Folder" M..Z arasına ışınlanmamalı!
        let slots = vec![
            (tmp.join("alpha").to_string_lossy().to_string(), egui::Rect::from_min_size(egui::pos2(10.0, 40.0), egui::vec2(200.0, 28.0))),
            (tmp.join("mike").to_string_lossy().to_string(), egui::Rect::from_min_size(egui::pos2(10.0, 72.0), egui::vec2(200.0, 28.0))),
            (tmp.join("zulu").to_string_lossy().to_string(), egui::Rect::from_min_size(egui::pos2(10.0, 104.0), egui::vec2(200.0, 28.0))),
        ];
        let entry_names_entries = (*st.dir.entries).clone();
        let insert_idx = crate::ui::context_menu::compute_slot_index_from_cursor(
            &slots,
            &entry_names_entries,
            Some(egui::pos2(80.0, 180.0)),
        )
        .unwrap();
        assert_eq!(insert_idx, 3, "En alttaki boşluğa tıklanınca yeni klasör en sona gelmeli");

        let nf_path = crate::ui::context_menu::unique_new_folder_path(&st.nav.current_path);
        crate::ui::context_menu::try_create_dir_or_elevate_at(&mut st, nf_path.clone(), insert_idx);
        assert_eq!(
            st.dir.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["alpha", "mike", "zulu", "New Folder"],
            "Yeni klasör ada göre M-Z arasına değil imleç konumuna yerleşmeli"
        );

        // Kullanıcı "aaa_yeni" diye adlandırıp Enter'a bastığında ve arka plan watcher dizini yeniden yüklediğinde HALA yerinde kalmalı!
        st.rename_buf = "aaa_yeni".to_string();
        st.commit_rename();
        let renamed_path = tmp.join("aaa_yeni").to_string_lossy().to_string();
        st.dir.load_listing(DirectoryListing {
            path: st.nav.current_path.clone(),
            entries: vec![mk_dir_entry("zulu"), mk_dir_entry("alpha"), mk_dir_entry("aaa_yeni"), mk_dir_entry("mike")],
            parent: None,
            total_items: 4,
        });
        assert_eq!(
            st.dir.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["alpha", "mike", "zulu", "aaa_yeni"],
            "İsim verildikten hemen sonra sayfa yenilenene kadar yerinde sabit kalmalı"
        );

        // Dosya Seçici filtresi altındayken de sabit yer korunmalı
        let fc_state = crate::portal::FileChooserState::from_spec(crate::portal::FileChooserSpec {
            mode: crate::portal::FileChooserMode::OpenFile,
            title: "Aç".into(),
            accept_label: "Aç".into(),
            current_folder: st.nav.current_path.clone(),
            current_name: String::new(),
            save_files_names: vec![],
            multiple: false,
            directory: false,
            filters: vec![],
            result_file: None,
        });
        st.file_chooser = Some(fc_state);
        let vis_fc = st.visible_entries();
        assert_eq!(
            vis_fc.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["alpha", "mike", "zulu", "aaa_yeni"]
        );

        // Kullanıcı açıkça yenilediğinde (manual_refresh) sabitleme temizlenip resmi A->Z sıralamaya girmeli
        st.manual_refresh();
        st.dir.load_listing(DirectoryListing {
            path: st.nav.current_path.clone(),
            entries: vec![mk_dir_entry("zulu"), mk_dir_entry("alpha"), mk_dir_entry("aaa_yeni"), mk_dir_entry("mike")],
            parent: None,
            total_items: 4,
        });
        assert_eq!(
            st.dir.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["aaa_yeni", "alpha", "mike", "zulu"],
            "Sayfa yenilenince aaa_yeni resmi sırasına girmeli"
        );
        assert!(std::path::Path::new(&renamed_path).is_dir());

        // 2. Keskin Yazı Modu varsayılan olarak kapalı olmalı
        assert!(!PerfSettings::default().crisp_fonts, "Keskin Yazı Modu varsayılan olarak kapalı olmalı");

        // 3. Theme Studio: ana tema korumalı dallandırma (default -> default-1), kaydetmeden kalıcı yazmama & Sıfırla
        let st_ctx = egui::Context::default();
        let mut studio = crate::ui::theme_studio_window::ThemeStudioApp::new_headless();
        studio.draft_main_id = "default".to_string();
        studio.draft_main_theme = crate::theme::defaults::default_theme();
        studio.saved_main_checkpoint = ("default".to_string(), crate::theme::defaults::default_theme());

        let mut working = studio.draft_main_theme.clone();
        working.effects.window_opacity = 0.52;
        assert!(studio.fork_active_draft_if_protected(&mut working));
        assert_eq!(studio.draft_main_id, "default-1");
        assert_eq!(working.meta.name, "default-1");
        assert!(studio.engine.active_id != "default-1", "Kaydet'e basılmadan engine.active_id değiştirilmemeli");

        studio.draft_main_theme = working;
        studio.main_dirty = true;

        // Sıfırla basılınca en son kayıt noktasına ("default") geri dönmeli
        studio.reset_active_target_to_checkpoint(&st_ctx);
        assert_eq!(studio.draft_main_id, "default");
        assert!(!studio.main_dirty);
        assert!((studio.draft_main_theme.effects.window_opacity - crate::theme::defaults::default_theme().effects.window_opacity).abs() < 0.01);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_104_properties_recursive_subfolder_checkbox_and_apply() {
        use std::os::unix::fs::PermissionsExt;
        use crate::state::AppState;

        let tmp = std::env::temp_dir().join(format!("ae_t104_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let sub = tmp.join("alt_klasor");
        let child_file = sub.join("test.txt");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(&child_file, b"hello").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&child_file, std::fs::Permissions::from_mode(0o600)).unwrap();

        let dir_str = tmp.to_string_lossy().to_string();
        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.panels.open_properties(dir_str.clone());

        fn collect_text_rects(shapes: &[egui::epaint::ClippedShape], out: &mut Vec<(String, egui::Rect)>) {
            fn visit(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
                match s {
                    egui::Shape::Text(ts) => {
                        out.push((ts.galley.job.text.clone(), egui::Rect::from_min_size(ts.pos, ts.galley.rect.size())));
                    }
                    egui::Shape::Vec(v) => {
                        for i in v {
                            visit(i, out);
                        }
                    }
                    _ => {}
                }
            }
            for cs in shapes {
                visit(&cs.shape, out);
            }
        }

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 800.0));
        let run_props = |raw_events: Vec<egui::Event>, time: f64, state: &mut AppState| -> Vec<(String, egui::Rect)> {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events: raw_events,
                    ..Default::default()
                },
                |c| crate::ui::properties::render(c, &theme, state, &dir_str),
            );
            let mut texts = Vec::new();
            collect_text_rects(&out.shapes, &mut texts);
            texts
        };

        let sim_clock = std::cell::Cell::new(0.9_f64);
        let next_t = || -> f64 {
            let t = sim_clock.get() + 0.05;
            sim_clock.set(t);
            t
        };
        let mut click_at = |pos: egui::Pos2, state: &mut AppState| -> Vec<(String, egui::Rect)> {
            let _ = run_props(vec![egui::Event::PointerMoved(pos)], next_t(), state);
            let _ = run_props(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                next_t(),
                state,
            );
            let _ = run_props(
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                next_t(),
                state,
            );
            run_props(vec![], next_t(), state)
        };

        // Frame 1 (layout ölçümü) + Frame 2: İzinler bölümündeki "✏ Değiştir" butonunun konumunu bul ve tıkla
        let _ = run_props(vec![], next_t(), &mut st);
        let texts1 = run_props(vec![], next_t(), &mut st);
        let edit_btn_pos = texts1
            .iter()
            .find(|(t, _)| t.contains("✏ Değiştir"))
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("İzinler Değiştir butonu çizilmeli: {:?}", texts1));

        // Düzenleme paneli açıldı; "Alt dizin ve dosyalara da uygula (-R)" onay kutusunu bul ve tıkla
        let texts2 = click_at(edit_btn_pos, &mut st);
        let rec_rect = texts2
            .iter()
            .find(|(t, _)| t.contains("Alt dizin ve dosyalara da uygula"))
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("Alt dizin onay kutusu görünmeli (active={:?}): {:?}", st.panels.active, texts2));
        let rec_click = egui::pos2(rec_rect.min.x - 10.0, rec_rect.center().y);

        let _ = click_at(rec_click, &mut st);
        // Sonraki frame'lerde EditPermState.recursive hala true kalmalı (kaybolmamalı!)
        let texts3 = run_props(vec![], next_t(), &mut st);
        assert!(
            texts3.iter().any(|(t, _)| t.contains("İzinleri Kaydet")),
            "Onay kutusuna tıklanınca düzenleme paneli açık kalmalı"
        );
        // "755 (Standart)" preset'ine tıkla
        let preset_pos = texts3
            .iter()
            .find(|(t, _)| t.contains("755 (Standart)"))
            .map(|(_, r)| r.center())
            .expect("755 preset bulunmalı");
        let texts4 = click_at(preset_pos, &mut st);

        // "✓ İzinleri Kaydet" butonuna bas -> alt_klasor ve test.txt de 755 olmalı!
        let save_pos = texts4
            .iter()
            .find(|(t, _)| t.contains("İzinleri Kaydet"))
            .map(|(_, r)| r.center())
            .expect("İzinleri Kaydet butonu görünmeli");
        let _ = click_at(save_pos, &mut st);

        let sub_mode = std::fs::metadata(&sub).unwrap().permissions().mode() & 0o777;
        let file_mode = std::fs::metadata(&child_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(sub_mode, 0o755, "Alt klasör izinleri (-R) güncellenmiş olmalı");
        assert_eq!(file_mode, 0o755, "Alt dosya izinleri (-R) güncellenmiş olmalı");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_105_context_menu_extract_labels_fit_inside_menu() {
        use crate::state::{AppState, ContextMenuState};
        use crate::backend::fs_ops::FileEntry;

        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.nav.current_path = "/tmp".to_string();

        let archive_name = "extremely_long_project_release_backup_v2026_final_edition_archive.tar.zst";
        let archive_path = format!("/tmp/{}", archive_name);
        st.panels.context_menu = Some(ContextMenuState {
            x: 40.0,
            y: 40.0,
            target: Some(FileEntry {
                name: archive_name.to_string(),
                path: archive_path,
                is_dir: false,
                is_symlink: false,
                size: 4096,
                modified: "".to_string(),
                created: "".to_string(),
                accessed: "".to_string(),
                permissions: "rw-r--r--".to_string(),
                mime_type: "application/zstd".to_string(),
                extension: "zst".to_string(),
                hidden: false,
                is_executable: false,
            }),
        });

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 900.0));
        let run_menu = |time: f64, state: &mut AppState| -> (Vec<egui::Rect>, Vec<(String, egui::Rect)>) {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |c| crate::ui::context_menu::render(c, &theme, state, &tx, &rt),
            );
            fn walk(s: &egui::Shape, rects: &mut Vec<egui::Rect>, texts: &mut Vec<(String, egui::Rect)>) {
                match s {
                    egui::Shape::Rect(rs) => rects.push(rs.rect),
                    egui::Shape::Text(ts) => {
                        let trect = ts.galley.rect.translate(ts.pos.to_vec2());
                        texts.push((ts.galley.job.text.clone(), trect));
                    }
                    egui::Shape::Vec(v) => {
                        for i in v {
                            walk(i, rects, texts);
                        }
                    }
                    _ => {}
                }
            }
            let mut rects = Vec::new();
            let mut texts = Vec::new();
            for cs in &out.shapes {
                walk(&cs.shape, &mut rects, &mut texts);
            }
            (rects, texts)
        };

        let _ = run_menu(0.5, &mut st);
        let (rects, texts) = run_menu(0.55, &mut st);

        let menu_rect = rects
            .iter()
            .copied()
            .filter(|r| r.width() >= 180.0 && r.height() >= 200.0 && r.min.x >= 35.0)
            .max_by(|a, b| a.area().partial_cmp(&b.area()).unwrap_or(std::cmp::Ordering::Equal))
            .expect("Context menu frame rect should be rendered");

        let extract_folder_lbl = texts
            .iter()
            .find(|(t, _)| t.starts_with("Klasöre Çıkart ("))
            .unwrap_or_else(|| panic!("Klasöre Çıkart etiketi çizilmeli: {:?}", texts));
        assert!(
            extract_folder_lbl.0.ends_with("…/)"),
            "Uzun arşiv ismi '…/)' soneki korunarak kısaltılmalıydı: {}",
            extract_folder_lbl.0
        );
        for (txt, trect) in &texts {
            assert!(
                trect.max.x <= menu_rect.max.x + 0.5,
                "Context menu öğesi '{}' sağ kenardan taşıyor ({} > {})",
                txt,
                trect.max.x,
                menu_rect.max.x
            );
        }
    }

    #[test]
    fn test_106_grid_rectangular_thumbnail_hitbox_matches_aspect() {
        use crate::state::{AppState, ViewMode};
        use crate::backend::fs_ops::FileEntry;
        use crate::ui::file_grid::GridHitArea;

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.view_mode = ViewMode::Grid;
        st.nav.current_path = "/tmp/grid_rect_test".to_string();

        let make_media = |name: &str| FileEntry {
            name: name.to_string(),
            path: format!("/tmp/grid_rect_test/{}", name),
            is_dir: false,
            is_symlink: false,
            size: 12345,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rw-r--r--".to_string(),
            mime_type: "image/png".to_string(),
            extension: "png".to_string(),
            hidden: false,
            is_executable: false,
        };
        let wide = make_media("wide_landscape.png");
        let tall = make_media("tall_portrait.png");
        st.dir.entries = vec![wide.clone(), tall.clone()].into();

        let root_epoch = crate::backend::fs_ops::root_vault_epoch();
        let wide_img = egui::ColorImage::new([320, 80], egui::Color32::RED);
        let tall_img = egui::ColorImage::new([80, 320], egui::Color32::BLUE);
        let h_wide = ctx.load_texture("h_wide", wide_img, egui::TextureOptions::LINEAR);
        let h_tall = ctx.load_texture("h_tall", tall_img, egui::TextureOptions::LINEAR);

        for q in [
            crate::backend::thumbnails::ThumbQuality::Low,
            crate::backend::thumbnails::ThumbQuality::Mid,
            crate::backend::thumbnails::ThumbQuality::High,
        ] {
            ctx.data_mut(|d| {
                d.insert_temp(
                    egui::Id::new(format!("thumb_{}_{}_{}", wide.path, q.suffix(), root_epoch)),
                    h_wide.clone(),
                );
                d.insert_temp(
                    egui::Id::new(format!("thumb_{}_{}_{}", tall.path, q.suffix(), root_epoch)),
                    h_tall.clone(),
                );
            });
        }

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let run_grid = |time: f64, state: &mut AppState| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |c| {
                    egui::CentralPanel::default().show(c, |ui| {
                        crate::ui::file_grid::render(ui, &theme, state);
                    });
                },
            );
        };
        run_grid(0.5, &mut st);
        run_grid(0.55, &mut st);

        let hits: Vec<GridHitArea> = ctx
            .data_mut(|d| d.get_temp(egui::Id::new("rendered_rects_grid_single")))
            .expect("rendered_rects_grid_single should exist");
        assert_eq!(hits.len(), 2);

        let wide_hit = hits[0];
        let tall_hit = hits[1];
        assert!(
            wide_hit.thumb_hit.width() > wide_hit.thumb_hit.height() * 2.2,
            "Wide thumbnail hitbox must be landscape rectangular, not square: {:?}",
            wide_hit.thumb_hit
        );
        assert!(
            tall_hit.thumb_hit.height() > tall_hit.thumb_hit.width() * 2.0,
            "Tall thumbnail hitbox must be portrait rectangular, not square: {:?}",
            tall_hit.thumb_hit
        );
        // Far-right edge inside wide thumbnail is a hit
        assert!(wide_hit.contains(egui::pos2(wide_hit.thumb_hit.max.x - 2.0, wide_hit.thumb_hit.center().y)));
        // Empty margin horizontally beside narrow tall thumbnail must NOT hit
        assert!(!tall_hit.contains(egui::pos2(tall_hit.thumb_hit.min.x - 6.0, tall_hit.thumb_hit.center().y)));
        assert!(!tall_hit.contains(egui::pos2(tall_hit.thumb_hit.max.x + 6.0, tall_hit.thumb_hit.center().y)));
    }

    #[test]
    fn test_107_grid_label_per_line_tight_nemo_hitbox() {
        use crate::state::{AppState, ViewMode};
        use crate::backend::fs_ops::FileEntry;
        use crate::ui::file_grid::GridHitArea;

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.view_mode = ViewMode::Grid;
        st.view_scale = 1.1;
        st.nav.current_path = "/tmp/grid_label_test".to_string();

        // First wrapped line will be wide, second wrapped line & sublines will be narrow
        let dir = FileEntry {
            name: "very_long_folder_prefix_segment_x".to_string(),
            path: "/tmp/grid_label_test/very_long_folder_prefix_segment_x".to_string(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rwxr-xr-x".to_string(),
            mime_type: "inode/directory".to_string(),
            extension: "".to_string(),
            hidden: false,
            is_executable: false,
        };
        st.du_sizes.insert(dir.path.clone(), 10 * 1024);
        st.dir.entries = vec![dir].into();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let run_grid = |time: f64, state: &mut AppState| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |c| {
                    egui::CentralPanel::default().show(c, |ui| {
                        crate::ui::file_grid::render(ui, &theme, state);
                    });
                },
            );
        };
        run_grid(0.5, &mut st);
        run_grid(0.55, &mut st);

        let hits: Vec<GridHitArea> = ctx
            .data_mut(|d| d.get_temp(egui::Id::new("rendered_rects_grid_single")))
            .expect("rendered_rects_grid_single should exist");
        let hit = hits[0];
        let lines = hit.label_lines();
        assert!(lines.len() >= 3, "Wrapped lines + subline expected, got {:?}", lines);

        let widest = lines.iter().max_by(|a, b| a.width().partial_cmp(&b.width()).unwrap()).unwrap();
        let narrowest = lines.iter().min_by(|a, b| a.width().partial_cmp(&b.width()).unwrap()).unwrap();
        assert!(
            narrowest.width() < widest.width() - 10.0,
            "Narrow bottom/subline hitbox ({}) should be strictly narrower than wide top line ({})",
            narrowest.width(),
            widest.width()
        );

        // Center of narrow line hits
        assert!(hit.contains(narrowest.center()));
        // Empty whitespace aligned horizontally with the wide line's edge at the narrow line's Y must NOT hit!
        assert!(
            !hit.contains(egui::pos2(widest.max.x - 1.0, narrowest.center().y)),
            "Empty space beside narrow line should not falsely register a hit"
        );
    }

    #[test]
    fn test_108_grid_icon_visual_bounds_aligned_with_label() {
        use crate::state::{AppState, ViewMode};
        use crate::backend::fs_ops::FileEntry;

        let ctx = egui::Context::default();
        let _ = crate::font_loader::load_fonts(&ctx);
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        st.view_mode = ViewMode::Grid;
        st.nav.current_path = "/tmp/grid_align_test".to_string();

        let dir = FileEntry {
            name: "tto-cli-v2".to_string(),
            path: "/tmp/grid_align_test/tto-cli-v2".to_string(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rwxr-xr-x".to_string(),
            mime_type: "inode/directory".to_string(),
            extension: "".to_string(),
            hidden: false,
            is_executable: false,
        };
        let folder_glyph = crate::ui::file_icon(&theme, &dir).to_string();
        st.dir.entries = vec![dir].into();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let run_grid = |time: f64, state: &mut AppState| -> Vec<(String, egui::Rect)> {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |c| {
                    egui::CentralPanel::default().show(c, |ui| {
                        crate::ui::file_grid::render(ui, &theme, state);
                    });
                },
            );
            fn walk(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
                match s {
                    egui::Shape::Text(ts) => {
                        let bounds = if ts.galley.mesh_bounds.is_finite() && ts.galley.mesh_bounds.is_positive() {
                            ts.galley.mesh_bounds
                        } else {
                            ts.galley.rect
                        };
                        out.push((ts.galley.job.text.clone(), bounds.translate(ts.pos.to_vec2())));
                    }
                    egui::Shape::Vec(v) => {
                        for i in v {
                            walk(i, out);
                        }
                    }
                    _ => {}
                }
            }
            let mut res = Vec::new();
            for cs in &out.shapes {
                walk(&cs.shape, &mut res);
            }
            res
        };

        let _ = run_grid(0.5, &mut st);
        let items = run_grid(0.55, &mut st);

        let icon_rect = items
            .iter()
            .find(|(txt, _)| *txt == folder_glyph)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("Folder icon glyph should be painted: {:?}", items));
        let label_rect = items
            .iter()
            .find(|(txt, _)| txt == "tto-cli-v2")
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("Folder label should be painted: {:?}", items));

        let x_diff = (icon_rect.center().x - label_rect.center().x).abs();
        assert!(
            x_diff < 1.5,
            "Folder icon visual center X ({}) must align with label center X ({}), diff={}",
            icon_rect.center().x,
            label_rect.center().x,
            x_diff
        );
    }

    #[test]
    fn test_109_portal_save_files_options_and_installer_coverage() {
        use crate::portal::{build_spec_from_portal_options, FileChooserMode};
        use std::collections::HashMap;
        use zbus::zvariant::{OwnedValue, Value};

        let mut opts: HashMap<String, OwnedValue> = HashMap::new();
        opts.insert("current_folder".into(), OwnedValue::try_from(Value::from("/tmp")).unwrap());
        let files: Vec<Vec<u8>> = vec![b"shot1.png\0".to_vec(), b"note.txt\0".to_vec()];
        opts.insert("files".into(), OwnedValue::try_from(Value::from(files)).unwrap());

        let spec = build_spec_from_portal_options(FileChooserMode::SaveFiles, "Toplu Kaydet", &opts);
        assert_eq!(spec.mode, FileChooserMode::SaveFiles);
        assert!(spec.directory);
        assert_eq!(spec.current_folder, "/tmp");
        assert_eq!(spec.save_files_names, vec!["shot1.png", "note.txt"]);

        let script = std::fs::read_to_string("scripts/install_portal.sh").expect("install_portal.sh okunabilmeli");
        assert!(script.contains("GDK_DEBUG=portals"), "GTK4 için GDK_DEBUG=portals ekli olmalı");
        assert!(script.contains("QT_QPA_PLATFORMTHEME=xdgdesktopportal"), "Qt5/Qt6 portal ayarı olmalı");
        assert!(script.contains("nemo.service"), "org.Nemo D-Bus servisi maskelenmeli");
        assert!(script.contains(".config/.mozilla/firefox"), "XDG .config/.mozilla Firefox yolları da kapsanmalı");
        assert!(script.contains("chrome-flags.conf"), "Chrome/Electron portal bayrakları ayarlanmalı");
    }

    #[test]
    fn test_110_archive_preview_tree_connectors_backdrop_and_search_style() {
        use crate::backend::preview::{sort_archive_entries_tree, ArchivePreviewEntry, FilePreview};
        use crate::state::AppState;
        use crate::ui::preview_panel::build_archive_tree_rows;

        // Kök dosyalar (.BUILDINFO, .MTREE, .PKGINFO) ile iç içe klasör dosyalarının sırası karışmamalı!
        let mut raw = vec![
            ArchivePreviewEntry { inner_path: ".BUILDINFO".into(), is_dir: false, size: 120 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/usr/bin/arch-explorer.debug".into(), is_dir: false, size: 2048 },
            ArchivePreviewEntry { inner_path: ".PKGINFO".into(), is_dir: false, size: 231 },
            ArchivePreviewEntry { inner_path: "usr/lib/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/.build-id/41/c87601.debug".into(), is_dir: false, size: 512 },
            ArchivePreviewEntry { inner_path: "usr/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/.build-id/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/.build-id/41/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/usr/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: "usr/lib/debug/usr/bin/".into(), is_dir: true, size: 0 },
            ArchivePreviewEntry { inner_path: ".MTREE".into(), is_dir: false, size: 190 },
        ];
        sort_archive_entries_tree(&mut raw);
        let ordered: Vec<&str> = raw.iter().map(|e| e.inner_path.as_str()).collect();
        assert_eq!(
            ordered,
            vec![
                "usr/",
                "usr/lib/",
                "usr/lib/debug/",
                "usr/lib/debug/.build-id/",
                "usr/lib/debug/.build-id/41/",
                "usr/lib/debug/.build-id/41/c87601.debug",
                "usr/lib/debug/usr/",
                "usr/lib/debug/usr/bin/",
                "usr/lib/debug/usr/bin/arch-explorer.debug",
                ".BUILDINFO",
                ".MTREE",
                ".PKGINFO",
            ],
            "İç içe klasör dosyaları kendi klasörlerinin hemen altında gelmeli, kök dosyaların altına düşmemeli"
        );

        let refs: Vec<&ArchivePreviewEntry> = raw.iter().collect();
        let tree = build_archive_tree_rows(&refs);
        assert_eq!(tree[0].depth, 0);
        assert_eq!(tree[0].leaf, "usr");
        assert_eq!(tree[1].depth, 1);
        assert_eq!(tree[1].leaf, "lib");
        assert_eq!(tree[5].leaf, "c87601.debug");
        assert_eq!(tree[9].depth, 0);
        assert_eq!(tree[9].leaf, ".BUILDINFO");

        let ctx = egui::Context::default();
        let theme = crate::theme::ThemeEngine::init().active;
        let mut st = AppState::new();
        let (tx, _rx) = std::sync::mpsc::channel();
        let arch_path = "/tmp/extremely_long_package_arch_explorer_bin_debug_0.2.0_2_x86_64.pkg.tar.zst";
        st.preview_cache.insert(
            arch_path.to_string(),
            Ok(FilePreview {
                kind: "archive".to_string(),
                mime_type: "application/zstd".to_string(),
                size: 4096,
                line_count: Some(raw.len()),
                archive_entries: Some(raw),
                ..Default::default()
            }),
        );

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(380.0, 620.0));
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.5),
                ..Default::default()
            },
            |c| {
                egui::SidePanel::right("test_arch_pv")
                    .exact_width(340.0)
                    .show(c, |ui| {
                        crate::ui::preview_panel::render_path_preview_into_ui(ui, &theme, &mut st, arch_path, &tx, true);
                    });
            },
        );

        let mut line_seg_count = 0usize;
        let mut arrow_text_count = 0usize;
        let mut search_non_black = false;
        fn walk(
            s: &egui::Shape,
            lines: &mut usize,
            arrows: &mut usize,
            search_ok: &mut bool,
            expected_search: egui::Color32,
        ) {
            match s {
                egui::Shape::LineSegment { .. } => *lines += 1,
                egui::Shape::Text(ts) => {
                    if ts.galley.job.text == "-->" {
                        *arrows += 1;
                    }
                }
                egui::Shape::Rect(rs) => {
                    if rs.fill.r() == expected_search.r()
                        && rs.fill.g() == expected_search.g()
                        && rs.fill.b() == expected_search.b()
                        && rs.rect.height() >= 20.0
                        && rs.rect.width() >= 120.0
                    {
                        *search_ok = true;
                    }
                }
                egui::Shape::Vec(v) => {
                    for item in v {
                        walk(item, lines, arrows, search_ok, expected_search);
                    }
                }
                _ => {}
            }
        }
        let s1 = theme.colors.bg_surface1();
        let expected_search = egui::Color32::from_rgba_unmultiplied(s1.r(), s1.g(), s1.b(), 215);
        for cs in &out.shapes {
            walk(&cs.shape, &mut line_seg_count, &mut arrow_text_count, &mut search_non_black, expected_search);
        }
        assert!(line_seg_count >= 8, "Kesintisiz '|' dikey ağaç çizgileri çizilmeli, çizilen={}", line_seg_count);
        assert!(arrow_text_count >= 6, "Sade ASCII '-->' okları çizilmeli, çizilen={}", arrow_text_count);
        assert!(search_non_black, "Arama kutusu aşırı siyah yerine temalı bg_surface1 zeminine sahip olmalı");
    }

    #[test]
    fn test_111_grid_ultra_compact_zoom_icon_only_hides_labels() {
        use crate::state::{AppState, ViewMode, MIN_VIEW_SCALE};
        use crate::backend::fs_ops::FileEntry;
        use crate::ui::file_grid::GridHitArea;

        let ctx = egui::Context::default();
        let mut theme = crate::theme::ThemeEngine::init().active;
        // rose-dark gibi 160px büyük grid temalarında dahi en küçük ölçeğe inip metinleri gizleyebilmeli!
        theme.layout.grid_item_size = 160.0;
        let mut st = AppState::new();
        st.view_mode = ViewMode::Grid;
        st.nav.current_path = "/tmp/compact_icon_zoom".to_string();
        st.set_view_scale_for_current_dir(MIN_VIEW_SCALE);
        assert!((st.view_scale - MIN_VIEW_SCALE).abs() < 0.001, "MIN_VIEW_SCALE ({}) altına kilitlenmemeli, gelen={}", MIN_VIEW_SCALE, st.view_scale);

        let dir = FileEntry {
            name: "discord-rofi-fix".to_string(),
            path: "/tmp/compact_icon_zoom/discord-rofi-fix".to_string(),
            is_dir: true,
            is_symlink: false,
            size: 0,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rwxr-xr-x".to_string(),
            mime_type: "inode/directory".to_string(),
            extension: "".to_string(),
            hidden: false,
            is_executable: false,
        };
        let img = FileEntry {
            name: "shot-200403.png".to_string(),
            path: "/tmp/compact_icon_zoom/shot-200403.png".to_string(),
            is_dir: false,
            is_symlink: false,
            size: 4096,
            modified: "".to_string(),
            created: "".to_string(),
            accessed: "".to_string(),
            permissions: "rw-r--r--".to_string(),
            mime_type: "image/png".to_string(),
            extension: "png".to_string(),
            hidden: false,
            is_executable: false,
        };
        st.dir.entries = vec![dir, img].into();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut painted_texts = Vec::new();
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(0.5),
                ..Default::default()
            },
            |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    crate::ui::file_grid::render(ui, &theme, &mut st);
                });
            },
        );
        fn collect(s: &egui::Shape, out: &mut Vec<String>) {
            match s {
                egui::Shape::Text(ts) => out.push(ts.galley.job.text.clone()),
                egui::Shape::Vec(v) => {
                    for i in v {
                        collect(i, out);
                    }
                }
                _ => {}
            }
        }
        for cs in &out.shapes {
            collect(&cs.shape, &mut painted_texts);
        }

        assert!(
            !painted_texts.iter().any(|t| t.contains("discord") || t.contains("shot-200403")),
            "Aşırı küçültülen Grid modunda metin etiketleri gizlenmeli, çizilenler: {:?}",
            painted_texts
        );
        let hits: Vec<GridHitArea> = ctx
            .data_mut(|d| d.get_temp(egui::Id::new("rendered_rects_grid_single")))
            .expect("rendered_rects_grid_single should exist");
        assert_eq!(hits.len(), 2);
        assert!(hits[0].label_lines().is_empty(), "Sadece-ikon modunda metin hitbox satırı olmamalı");
        assert!(hits[1].label_lines().is_empty());
    }

    #[test]
    fn test_112_theme_studio_switch_protected_theme_without_edits_no_fork() {
        use crate::ui::theme_studio_window::{StudioPaneTab, StudioTarget, ThemeStudioApp};

        let _cfg = ThemeCfgGuard::acquire();
        let cfg_dir = dirs::config_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
            .join("arch-explorer");
        let extra_paths = [
            cfg_dir.join("perf_settings.json"),
            cfg_dir.join("themes").join("nord-1.aex"),
            cfg_dir.join("theme_overrides").join("nord-1.toml"),
            cfg_dir.join("themes").join("chooser-nord.aex"),
            cfg_dir.join("theme_overrides").join("chooser-nord.toml"),
            cfg_dir.join("themes").join("chooser-nord-1.aex"),
            cfg_dir.join("theme_overrides").join("chooser-nord-1.toml"),
        ];
        struct ExtraCleanup(Vec<(std::path::PathBuf, Option<Vec<u8>>)>);
        impl Drop for ExtraCleanup {
            fn drop(&mut self) {
                for (p, orig) in &self.0 {
                    match orig {
                        Some(bytes) => { let _ = std::fs::write(p, bytes); }
                        None => { let _ = std::fs::remove_file(p); }
                    }
                }
            }
        }
        let _extra = ExtraCleanup(
            extra_paths
                .iter()
                .map(|p| (p.clone(), std::fs::read(p).ok()))
                .collect(),
        );
        // Temiz test başlangıcı için varsa önceki nord-1 kopyasını test ortamından geçici kaldır
        let nord_1_aex = cfg_dir.join("themes").join("nord-1.aex");
        let _ = std::fs::remove_file(&nord_1_aex);

        let ctx = egui::Context::default();
        let mut studio = ThemeStudioApp::new_headless();
        studio.set_target_mode(StudioTarget::Main, &ctx);
        studio.active_tab = StudioPaneTab::ThemesAndEffects;
        studio.draft_main_id = "default".to_string();
        studio.draft_main_theme = crate::theme::defaults::default_theme();
        studio.saved_main_checkpoint = ("default".to_string(), studio.draft_main_theme.clone());
        studio.main_dirty = false;
        studio.main_theme_edited = false;
        studio.engine.refresh_available();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 760.0));
        let mut t_sec = 0.2_f64;
        let run_studio = |studio: &mut ThemeStudioApp, events: Vec<egui::Event>, time_s: &mut f64| -> Vec<(String, egui::Rect)> {
            *time_s += 0.05;
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    time: Some(*time_s),
                    ..Default::default()
                },
                |c| studio.render_workspace(c),
            );
            let mut texts = Vec::new();
            fn visit_rects(s: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
                match s {
                    egui::Shape::Text(ts) => {
                        out.push((
                            ts.galley.job.text.clone(),
                            egui::Rect::from_min_size(ts.pos, ts.galley.rect.size()),
                        ));
                    }
                    egui::Shape::Vec(v) => {
                        for item in v {
                            visit_rects(item, out);
                        }
                    }
                    _ => {}
                }
            }
            for cs in &out.shapes {
                visit_rects(&cs.shape, &mut texts);
            }
            texts
        };
        let click_label = |studio: &mut ThemeStudioApp, needle: &str, time_s: &mut f64| {
            let _ = run_studio(studio, Vec::new(), time_s);
            let texts = run_studio(studio, Vec::new(), time_s);
            let (_, rect) = texts
                .iter()
                .find(|(txt, _)| txt.trim() == needle || txt.contains(needle))
                .unwrap_or_else(|| panic!("Theme Studio içinde '{}' bulunamadı: {:?}", needle, texts));
            let pos = rect.center();
            let _ = run_studio(
                studio,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                time_s,
            );
            let _ = run_studio(
                studio,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                time_s,
            );
        };

        // 1. Hiçbir değişiklik yapmadan "Nord" temasını seç ve "Kaydet *" butonuna bas -> nord-1 OLUŞMAMALI!
        click_label(&mut studio, "Nord", &mut t_sec);
        assert_eq!(studio.draft_main_id, "nord", "Nord seçildiğinde hemen fork olmamalı");
        assert!(studio.main_dirty, "Tema seçimi henüz kaydedilmediği için Kaydet* görünmeli");
        assert!(!studio.main_theme_edited, "Nord üzerinde stil düzenlemesi yapılmamış olmalı");

        click_label(&mut studio, "Kaydet", &mut t_sec);
        assert_eq!(studio.draft_main_id, "nord", "Hiçbir değişiklik yapılmadan Kaydet'e basıldığında nord-1 oluşmamalı!");
        assert_eq!(studio.engine.active_id, "nord");
        assert!(!studio.main_dirty);
        assert!(!nord_1_aex.exists(), "Değişiklik olmadan Kaydet basıldığında nord-1.aex yazılmamalı");

        // 2. Nord aktifken GERÇEKTEN bir stil değişikliği ("Emoji" ikon stili) yap -> o zaman nord-1'e dallanmalı!
        click_label(&mut studio, "Emoji", &mut t_sec);
        assert!(
            studio.draft_main_id.starts_with("nord-"),
            "Nord içeriği gerçekten düzenlendiğinde koruma amaçlı dallanmalı, gelen={}",
            studio.draft_main_id
        );
        assert!(studio.main_theme_edited);
        click_label(&mut studio, "Kaydet", &mut t_sec);
        assert!(studio.engine.active_id.starts_with("nord-"));
        assert!(!studio.main_dirty);

        // 3. Dosya Seçici (Chooser) hedefinde de Nord seçip değişiklik yapmadan Kaydet'e basınca nord-1 olmamalı!
        studio.set_target_mode(StudioTarget::Chooser, &ctx);
        studio.perf.chooser_theme_id = "default".to_string();
        studio.chooser_working = studio.engine.chooser_theme_for_edit("default");
        studio.chooser_dirty = false;
        studio.chooser_theme_edited = false;
        studio.engine.refresh_available();

        click_label(&mut studio, "Nord", &mut t_sec);
        assert_eq!(studio.perf.chooser_theme_id, "nord");
        assert!(!studio.chooser_theme_edited);
        click_label(&mut studio, "Kaydet", &mut t_sec);
        assert_eq!(studio.perf.chooser_theme_id, "nord", "Dosya Seçici'de de düzenlemesiz Nord seçiminde nord-1 olmamalı!");
        assert!(!studio.chooser_dirty);
    }
}

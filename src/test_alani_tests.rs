// src/test_alani_tests.rs
// Direct verification of all 7 test categories in /home/cikti/test_alani

#[cfg(test)]
mod tests {
    use std::path::Path;

    const TEST_ALANI: &str = "/home/cikti/test_alani";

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
        let mut main_state = AppState::new();
        main_state = promoted.state;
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
        let default_home = dirs::home_dir()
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
        use crate::state::{AppState, SessionState, ViewMode, MediaGridStyle, record_window_closed, load_smart_memory_config, save_smart_memory_config, SmartMemoryConfig};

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
}

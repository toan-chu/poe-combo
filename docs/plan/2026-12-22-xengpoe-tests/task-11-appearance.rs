#[test]
fn the_vietnamese_title_face_has_every_letter_by_itself() {
    let Some(face) = vietnamese_title_font() else {
        return;
    }; // without Palatino Linotype the body font is used
    let mut fonts = FontDefinitions::empty();
    fonts
        .font_data
        .insert("face".into(), Arc::new(FontData::from_owned(face)));
    fonts
        .families
        .insert(FontFamily::Proportional, vec!["face".into()]);
    fonts
        .families
        .insert(FontFamily::Monospace, vec!["face".into()]);
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts);
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let titles = "Tổng giá trị Biểu đồ Tỷ giá Danh sách Đang treo bán · Merchant's Tab";
        assert!(
            ui.ctx()
                .fonts_mut(|fonts| fonts.has_glyphs(&egui::FontId::proportional(20.0), titles))
        );
    });
    output.textures_delta.clear();
}

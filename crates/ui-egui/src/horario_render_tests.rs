// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The timetable screen, painted. A real frame is rendered offscreen with wgpu (no display), saved
//! as a PNG when `MAILCRAFT_SHOTS_DIR` says where, and read back: the university's navy and lime
//! have to be in it, the grid's labels have to be drawn where the accessibility tree says they are,
//! and the controls the claustrum presses have to be large. A green run means the window is there,
//! not merely that it compiles.

use egui::Rect;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mailcraft_engine::Session;

use crate::horario::{HorarioApp, Seccion};
use crate::{MailApp, Services};

/// Wednesday 2026-10-14 16:00 UTC, the sample mailbox's afternoon.
const NOW: i64 = 1_791_993_600;

/// The screen's width and height, in points (the frame's pixels, one point each).
const ANCHO: f32 = 1360.0;
const ALTO: f32 = 900.0;

/// Universidad de Holguín's navy and lime, and the paper the timetable is drawn on.
const AZUL: [u8; 3] = [0x22, 0x2E, 0x58];
const VERDE: [u8; 3] = [0x92, 0xB9, 0x21];
const CREMA: [u8; 3] = [0xF5, 0xF7, 0xF0];

/// The window on the sample mailbox, showing the timetable from its demo plan, be it never so
/// often that the machine's own `horario-uho.json` is what the screen would otherwise open.
fn ventana() -> Harness<'static, MailApp> {
    let mut app = MailApp::new(Session::at(mailcraft_engine::sample::mailbox(NOW, 0), NOW, 0), Services::default());
    app.autosave = false;
    app.horario = HorarioApp::nuevo();
    app.horario.horario = mailcraft_horario::modelo::Horario::demo();
    app.horario.ruta = std::env::temp_dir().join("horario-render-tests.json");
    app.horario.seccion = Seccion::Horario;
    let mut ventana = Harness::builder()
        .with_accessibility_check(false)
        .allow_missing_glyphs()
        .with_size(egui::vec2(ANCHO, ALTO))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, app: &mut MailApp| {
                let ctx = ui.ctx().clone();
                app.logic(&ctx);
                app.ui(ui);
            },
            app,
        );
    ventana.run_steps(6);
    ventana
}

/// The frame as it is, and, when `MAILCRAFT_SHOTS_DIR` names a folder, also a PNG of it there (and
/// a small one, which is what a run's checks tab can carry).
fn fotograma(ventana: &mut Harness<'static, MailApp>, nombre: &str) -> image::RgbaImage {
    let img = ventana.render().expect("the window renders offscreen");
    if let Ok(dir) = std::env::var("MAILCRAFT_SHOTS_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("a folder for the shots");
        img.save(dir.join(format!("horario-{nombre}.png"))).expect("save the shot");
        miniatura(&img, 20).save(dir.join(format!("horario-{nombre}-mini.png"))).expect("save the small shot");
        miniatura(&img, 40).save(dir.join(format!("horario-{nombre}-tiny.png"))).expect("save the smallest shot");
    }
    img
}

/// The frame shrunk by averaging `bloque`×`bloque` blocks of pixels: enough to see where the header,
/// the grid, the side panel and the cards are, small enough to travel in a line of the checks tab.
fn miniatura(img: &image::RgbaImage, bloque: u32) -> image::RgbaImage {
    let (ancho, alto) = (img.width() / bloque, img.height() / bloque);
    image::RgbaImage::from_fn(ancho, alto, |x, y| {
        let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
        for dx in 0..bloque {
            for dy in 0..bloque {
                let p = img.get_pixel(x * bloque + dx, y * bloque + dy);
                r += u32::from(p[0]);
                g += u32::from(p[1]);
                b += u32::from(p[2]);
                n += 1;
            }
        }
        let media = |suma: u32| u8::try_from(suma / n).unwrap_or(0);
        image::Rgba([media(r), media(g), media(b), 255])
    })
}

/// How much of the frame is `querido`, give or take `tolerancia` on each channel.
fn parte(img: &image::RgbaImage, querido: [u8; 3], tolerancia: i16) -> f64 {
    let cerca = |a: u8, b: u8| (i16::from(a) - i16::from(b)).abs() <= tolerancia;
    let mut iguales = 0u64;
    for p in img.pixels() {
        if cerca(p[0], querido[0]) && cerca(p[1], querido[1]) && cerca(p[2], querido[2]) {
            iguales += 1;
        }
    }
    iguales as f64 / (f64::from(img.width()) * f64::from(img.height()))
}

/// How many different colours the frame has: a blank or single-coloured surface has next to none.
fn colores(img: &image::RgbaImage) -> usize {
    let mut vistos = std::collections::HashSet::new();
    for p in img.pixels() {
        vistos.insert([p[0], p[1], p[2]]);
    }
    vistos.len()
}

/// The rectangle `r` in the frame's pixels (the frame is one pixel to the point unless the harness
/// renders at another scale).
fn pixeles(img: &image::RgbaImage, r: Rect) -> (u32, u32, u32, u32) {
    let escala = f32::from(u16::try_from(img.width()).unwrap_or(1)) / ANCHO;
    let x0 = (r.min.x.max(0.0) * escala).round() as u32;
    let y0 = (r.min.y.max(0.0) * escala).round() as u32;
    let x1 = ((r.max.x.max(0.0) * escala).round() as u32).min(img.width());
    let y1 = ((r.max.y.max(0.0) * escala).round() as u32).min(img.height());
    (x0, y0, x1, y1)
}

/// How many ink-dark pixels `r` holds: letters, numbers and marks, which are what a label paints.
fn tinta(img: &image::RgbaImage, r: Rect) -> usize {
    let (x0, y0, x1, y1) = pixeles(img, r);
    let mut oscuros = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x, y);
            let luz = (299 * u32::from(p[0]) + 587 * u32::from(p[1]) + 114 * u32::from(p[2])) / 1000;
            if luz < 150 {
                oscuros += 1;
            }
        }
    }
    oscuros
}

/// A label the screen draws, with its rectangle on the screen and the ink inside it.
fn esta_pintado(ventana: &Harness<'static, MailApp>, img: &image::RgbaImage, etiqueta: &str) {
    let r = ventana.get_by_label(etiqueta).rect();
    assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= ANCHO && r.max.y <= ALTO, "«{etiqueta}» is on the screen: {r:?} of {ANCHO}×{ALTO}");
    assert!(tinta(img, r) >= 8, "«{etiqueta}» is painted where the window says it is: {r:?}");
}

#[test]
fn the_window_paints_the_grid_in_the_universitys_colours() {
    let mut ventana = ventana();
    let img = fotograma(&mut ventana, "rejilla");
    assert!(img.width() >= 1000 && img.height() >= 600, "the whole window was rendered: {}×{}", img.width(), img.height());
    let azul = parte(&img, AZUL, 10);
    let verde = parte(&img, VERDE, 10);
    let crema = parte(&img, CREMA, 6);
    let colores = colores(&img);
    println!("rejilla: azul {azul:.4}, verde {verde:.4}, crema {crema:.4}, colores {colores}");
    assert!(colores >= 64, "the frame is a drawn window, not a flat surface: {colores} colours");
    assert!(azul >= 0.04, "the navy of the header and the headings is painted: {azul:.4}");
    assert!(verde >= 0.002, "the lime of the tab, the rule and the button is painted: {verde:.4}");
    assert!(crema >= 0.10, "the paper of the grid is painted: {crema:.4}");
    // The labels are not only in the tree: they are drawn where the tree puts them.
    for etiqueta in ["Rejilla semanal", "Lunes", "Miércoles", "Viernes", "Conflictos y carga"] {
        esta_pintado(&ventana, &img, etiqueta);
    }
}

#[test]
fn the_controls_are_big_enough_for_third_age_eyes() {
    let ventana = ventana();
    // The screen paints with both themes' styles ordered the same way, so either reads the sizes.
    let estilo = ventana.ctx.style_of(egui::Theme::Light);
    assert!(estilo.spacing.interact_size.y >= 44.0, "every target is at least 44 pt tall");
    let cuerpo = estilo.text_styles.get(&egui::TextStyle::Body).map_or(0.0, |f| f.size);
    let botones = estilo.text_styles.get(&egui::TextStyle::Button).map_or(0.0, |f| f.size);
    assert!(cuerpo >= 18.0, "the text is read at 18 pt or more: {cuerpo}");
    assert!(botones >= 18.0, "the buttons' text is read at 18 pt or more: {botones}");
    for seccion in ["Horario", "Docentes", "Asignaturas", "Versiones", "Exportar"] {
        let r = ventana.get_by_role_and_label(Role::Button, seccion).rect();
        assert!(r.height() >= 44.0, "the «{seccion}» tab is tall enough: {}", r.height());
        assert!(r.width() >= 44.0, "the «{seccion}» tab is wide enough: {}", r.width());
        assert!(r.max.x <= ANCHO && r.max.y <= ALTO, "the «{seccion}» tab can be reached: {r:?}");
    }
    for boton in ["+ Nueva lección", "Generar el resto", "Rehacer todo"] {
        let r = ventana.get_by_role_and_label(Role::Button, boton).rect();
        assert!(r.height() >= 44.0, "«{boton}» is tall enough: {}", r.height());
        assert!(r.max.x <= ANCHO && r.max.y <= ALTO, "«{boton}» can be reached: {r:?}");
    }
}

#[test]
fn the_teacher_list_and_its_form_are_painted() {
    let mut ventana = ventana();
    ventana.get_by_role_and_label(Role::Button, "Docentes").click();
    ventana.run_steps(4);
    assert_eq!(ventana.state().horario.seccion, Seccion::Docentes, "the tab brought the list in front");
    let img = fotograma(&mut ventana, "docentes");
    assert!(parte(&img, AZUL, 10) >= 0.02, "the list keeps the header's navy");
    assert!(colores(&img) >= 64, "the list is drawn");
    esta_pintado(&ventana, &img, "Los datos se guardan solos en el archivo del horario.");
    let agregar = ventana.get_by_role_and_label(Role::Button, "+ Agregar docente").rect();
    assert!(agregar.height() >= 44.0, "+ Agregar docente is a large target: {}", agregar.height());
    ventana.get_by_role_and_label(Role::Button, "+ Agregar docente").click();
    ventana.run_steps(4);
    assert!(ventana.state().horario.form.is_some(), "the form opened");
    let img = fotograma(&mut ventana, "formulario-docente");
    assert!(parte(&img, AZUL, 10) >= 0.02, "the form's title is in the navy");
    esta_pintado(&ventana, &img, "Agregar docente");
    esta_pintado(&ventana, &img, "Nombre y apellidos");
    for boton in ["Guardar", "Cancelar"] {
        let r = ventana.get_by_role_and_label(Role::Button, boton).rect();
        assert!(r.height() >= 44.0, "«{boton}» in the form is a large target: {}", r.height());
        assert!(r.min.x >= 0.0 && r.max.x <= ANCHO && r.max.y <= ALTO, "«{boton}» can be reached: {r:?}");
    }
    ventana.get_by_role_and_label(Role::Button, "Cancelar").click();
    ventana.run_steps(3);
    assert!(ventana.state().horario.form.is_none(), "Cancelar shut the form");
}

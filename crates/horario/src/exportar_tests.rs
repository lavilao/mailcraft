// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pruebas de la exportación del horario.

use crate::exportar::{correo, enlace_mailto, escapar, html, ics, nombre_archivo};
use crate::modelo::{Filtro, Horario};

#[test]
fn el_html_es_autonomo_y_lleva_la_identidad_de_la_universidad() {
    let horario = Horario::demo();
    let pagina = html(&horario, &Filtro::Todo);
    assert!(pagina.starts_with("<!doctype html>"));
    assert!(pagina.contains("Universidad de Holguín"));
    assert!(pagina.contains("#222e58"));
    assert!(pagina.contains("#92b921"));
    assert!(!pagina.contains("<script"), "la página no lleva scripts");
    assert!(!pagina.contains("http://") && !pagina.contains("https://"), "la página no trae recursos externos");
    // Una tarjeta por clase.
    assert_eq!(pagina.matches("<article class=\"clase\">").count(), horario.lecciones().len());
}

#[test]
fn el_html_escapa_el_texto_de_los_datos() {
    let mut horario = Horario::demo();
    if let Some(asignatura) = horario.asignaturas.first_mut() {
        asignatura.nombre = "Discreta <b>&\"".to_string();
    }
    let pagina = html(&horario, &Filtro::Todo);
    assert!(pagina.contains("Discreta &lt;b&gt;&amp;&quot;"), "el nombre debe ir escapado");
    assert!(!pagina.contains("<b>&\""), "no debe aparecer la etiqueta sin escapar");
    assert_eq!(escapar("<a>"), "&lt;a&gt;");
}

#[test]
fn el_html_por_docente_solo_trae_sus_clases() {
    let horario = Horario::demo();
    let filtro = Filtro::Profesor("p2".to_string());
    let esperadas = horario.filtrar(&filtro).len();
    let pagina = html(&horario, &filtro);
    assert_eq!(pagina.matches("<article class=\"clase\">").count(), esperadas);
    assert!(pagina.contains("Dayana Aguilera Pérez"));
}

#[test]
fn el_ics_lleva_una_serie_semanal_por_clase_y_pliega_las_lineas() {
    let horario = Horario::demo();
    let calendario = ics(&horario, &Filtro::Todo);
    assert!(calendario.starts_with("BEGIN:VCALENDAR\r\n"));
    assert!(calendario.trim_end().ends_with("END:VCALENDAR"));
    assert_eq!(calendario.matches("BEGIN:VEVENT").count(), horario.lecciones().len());
    assert_eq!(calendario.matches("RRULE:FREQ=WEEKLY;UNTIL=").count(), horario.lecciones().len());
    assert!(calendario.contains("DTSTART:20260907T080000"), "la primera clase cae el lunes 7 de septiembre");
    for linea in calendario.split("\r\n") {
        assert!(linea.len() <= 75, "línea ICS demasiado larga ({}): {linea}", linea.len());
        assert!(!linea.contains('\u{FFFD}'), "el plegado no debe romper caracteres");
    }
}

#[test]
fn el_correo_va_al_docente_del_filtro() {
    let horario = Horario::demo();
    let filtro = Filtro::Profesor("p2".to_string());
    let mensaje = correo(&horario, &filtro);
    assert_eq!(mensaje.destinatario, "d.aguilera@uho.edu.cu");
    assert!(mensaje.asunto.contains("2026-2027"));
    assert!(mensaje.cuerpo.contains("Dayana Aguilera Pérez"));
    assert!(mensaje.cuerpo.contains(&format!("{} semanas del período", horario.semanas())));

    let enlace = enlace_mailto(&mensaje);
    assert!(enlace.starts_with("mailto:d.aguilera@uho.edu.cu?subject="));
    assert!(enlace.contains("&body="));
    assert!(!enlace.contains(' '), "el enlace no puede llevar espacios sin codificar");
}

#[test]
fn el_nombre_de_archivo_es_seguro() {
    let horario = Horario::demo();
    let nombre = nombre_archivo(&horario, &Filtro::Profesor("p2".to_string()), "ics");
    assert!(nombre.starts_with("horario-docente-msc-dayana-aguilera-perez-2026-2027"));
    assert!(nombre.ends_with(".ics"));
    assert!(nombre.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')));

    let general = nombre_archivo(&horario, &Filtro::Todo, "html");
    assert_eq!(general, "horario-todo-el-horario-2026-2027.html");
}

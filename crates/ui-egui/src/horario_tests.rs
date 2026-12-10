// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The timetable screen's state, without a window: the forms keep, change and delete what they
//! say they do, a version is saved and restored, and the three exports write real files.

use mailcraft_horario::analisis::conflictos;
use mailcraft_horario::modelo::{Filtro, Historial, Horario, Leccion, PASOS_DE_DESHACER};

use crate::horario::{Borrado, Formulario, HorarioApp, Seccion};

fn app() -> (HorarioApp, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let app = HorarioApp::desde(dir.path().join("horario.json"));
    assert!(app.horario.lecciones().len() > 20, "the example plan");
    assert_eq!(app.seccion, Seccion::Horario);
    assert_eq!(app.filtro, Filtro::Todo);
    (app, dir)
}

/// Two lessons of the same group and teacher in different days: nothing clashes until one is moved
/// onto the other, which is what the screen has to notice on its own.
fn plan_sin_choques() -> Horario {
    let mut horario = Horario::demo();
    horario.asignaturas.retain(|a| a.id == "a1" || a.id == "a2");
    for asignatura in &mut horario.asignaturas {
        asignatura.profesor = Some("p1".to_string());
        asignatura.grupo = "g1".to_string();
        asignatura.encuentros = 1;
        asignatura.local_preferido = Some("l1".to_string());
    }
    if let Some(version) = horario.activa_mut() {
        version.lecciones = vec![
            Leccion { id: "e1".into(), asignatura: "a1".into(), dia: 0, turno: "t1".into(), local: Some("l1".into()), nota: String::new() },
            Leccion { id: "e2".into(), asignatura: "a2".into(), dia: 1, turno: "t1".into(), local: Some("l1".into()), nota: String::new() },
        ];
    }
    horario
}

#[test]
fn a_teacher_is_added_changed_and_deleted() {
    let (mut app, _dir) = app();
    let antes = app.horario.profesores.len();
    app.aplicar_docente(Formulario::Docente {
        id: None,
        nombre: "  MsC. Prueba de Docente  ".into(),
        categoria: 2,
        departamento: 1,
        correo: "prueba@uho.edu.cu".into(),
        umbral: "12".into(),
    });
    assert_eq!(app.horario.profesores.len(), antes + 1);
    let nuevo = app.horario.profesores.iter().find(|p| p.nombre == "MsC. Prueba de Docente").expect("the teacher just added");
    assert_eq!(nuevo.umbral, Some(12));
    assert_eq!(nuevo.categoria, "Auxiliar");
    assert_eq!(nuevo.departamento, "Matemática");
    let id = nuevo.id.clone();

    app.aplicar_docente(Formulario::Docente {
        id: Some(id.clone()),
        nombre: "MsC. Prueba Corregida".into(),
        categoria: 2,
        departamento: 1,
        correo: "prueba@uho.edu.cu".into(),
        umbral: String::new(),
    });
    assert_eq!(app.horario.profesores.len(), antes + 1);
    let corregido = app.horario.profesor(&id).expect("the teacher");
    assert_eq!(corregido.nombre, "MsC. Prueba Corregida");
    assert_eq!(corregido.umbral, None);

    app.aplicar_borrado(Borrado::Docente(id.clone(), corregido.nombre.clone()));
    assert!(app.horario.profesor(&id).is_none());
    assert_eq!(app.horario.profesores.len(), antes);
}

#[test]
fn a_subject_group_and_its_lesson_are_kept_and_removed() {
    let (mut app, _dir) = app();
    let asignaturas = app.horario.asignaturas.len();
    app.aplicar_asignatura(Formulario::Asignatura {
        id: None,
        nombre: "Prueba de asignatura".into(),
        codigo: "PRU-101".into(),
        grupo: 0,
        profesor: 1,
        encuentros: "2".into(),
        horas: "2".into(),
        tipo: 1,
        local: 0,
        observaciones: String::new(),
    });
    assert_eq!(app.horario.asignaturas.len(), asignaturas + 1);
    let nueva = app.horario.asignaturas.iter().find(|a| a.nombre == "Prueba de asignatura").expect("the subject just added");
    let indice = app.horario.asignaturas.iter().position(|a| a.id == nueva.id).expect("its place");
    assert_eq!(nueva.encuentros, 2);
    let id = nueva.id.clone();

    let lecciones = app.horario.lecciones().len();
    app.aplicar_leccion(Formulario::Leccion { id: None, asignatura: indice, dia: 2, turno: 1, local: 0, nota: "Traer guía".into() });
    assert_eq!(app.horario.lecciones().len(), lecciones + 1);
    let puesta = app.horario.lecciones().iter().find(|l| l.asignatura == id).expect("the lesson just placed");
    assert_eq!(puesta.dia, 2);
    assert_eq!(puesta.nota, "Traer guía");
    let leccion_id = puesta.id.clone();

    app.aplicar_borrado(Borrado::Leccion(leccion_id, "Prueba de asignatura".into()));
    assert!(!app.horario.lecciones().iter().any(|l| l.asignatura == id));

    app.aplicar_borrado(Borrado::Asignatura(id.clone(), "Prueba de asignatura".into()));
    assert!(app.horario.asignatura(&id).is_none());
    assert_eq!(app.horario.asignaturas.len(), asignaturas);
}

#[test]
fn a_version_is_saved_restored_and_the_last_one_cannot_go() {
    let (mut app, _dir) = app();
    let versiones = app.horario.versiones.len();
    app.guardar_version("Antes del cambio", "La que se enseña en el consejo");
    assert_eq!(app.horario.versiones.len(), versiones + 1);
    let nueva = app.horario.activa().expect("the version just saved");
    assert_eq!(nueva.nombre, "Antes del cambio");
    let id = nueva.id.clone();

    // A second version is the work in progress: emptying it leaves the saved one alone, which is
    // what restoring must bring back.
    app.guardar_version("Trabajo en curso", "");
    let activa_antes = app.horario.lecciones().len();
    assert_eq!(activa_antes, 34);
    if let Some(version) = app.horario.activa_mut() {
        version.lecciones.clear();
    }
    assert_eq!(app.horario.lecciones().len(), 0);
    let restaurada = app.horario.restaurar_version(&id).expect("a restored copy");
    app.horario.activa = restaurada;
    assert_eq!(app.horario.lecciones().len(), activa_antes);

    // The last version is never deleted: the plan always has one.
    while app.horario.versiones.len() > 1 {
        let id = app.horario.versiones[0].id.clone();
        app.aplicar_borrado(Borrado::Version(id.clone(), "una versión".into()));
    }
    assert_eq!(app.horario.versiones.len(), 1);
    let ultima = app.horario.versiones[0].id.clone();
    app.aplicar_borrado(Borrado::Version(ultima, "la última".into()));
    assert_eq!(app.horario.versiones.len(), 1);
}

#[test]
fn the_three_exports_write_real_files() {
    let (mut app, dir) = app();
    app.exportar_html();
    let html = app.ultimo_html.clone().expect("the HTML was written");
    let texto = std::fs::read_to_string(&html).expect("the HTML file");
    assert!(texto.to_lowercase().starts_with("<!doctype html>"));
    assert!(texto.contains("Universidad de Holguín"));
    assert!(texto.contains("222e58"));
    assert!(html.starts_with(&dir.path().display().to_string()));

    app.exportar_ics();
    let ics = app.ultimo_ics.clone().expect("the ICS was written");
    let calendario = std::fs::read_to_string(&ics).expect("the ICS file");
    assert!(calendario.starts_with("BEGIN:VCALENDAR"));
    assert!(calendario.contains("BEGIN:VEVENT"));

    app.preparar_correo();
    let correo = app.ultimo_correo.clone().expect("the draft");
    assert!(!correo.asunto.is_empty());
    assert!(correo.cuerpo.contains("horario docente"));
}

#[test]
fn los_choques_salen_solos_y_deshacer_los_quita() {
    let (mut app, _dir) = app();
    app.horario = plan_sin_choques();
    app.historial = Historial::nuevo(PASOS_DE_DESHACER);
    assert!(conflictos(&app.horario).is_empty(), "el punto de partida está limpio");

    // The same lesson is moved onto the other one: one edit, three clashes. Nothing asks for a
    // refresh: the analysis reads the plan as it is.
    let indice = app.horario.asignaturas.iter().position(|a| a.id == "a2").expect("a2 is in the plan");
    app.aplicar_leccion(Formulario::Leccion { id: Some("e2".into()), asignatura: indice, dia: 0, turno: 0, local: 1, nota: String::new() });
    let tipos: Vec<&str> = conflictos(&app.horario).iter().map(|c| c.tipo).collect();
    assert!(tipos.contains(&"docente"), "el docente en dos clases: {tipos:?}");
    assert!(tipos.contains(&"grupo"), "el grupo en dos clases: {tipos:?}");
    assert!(tipos.contains(&"local"), "el local ocupado dos veces: {tipos:?}");

    app.deshacer();
    assert!(conflictos(&app.horario).is_empty(), "deshacer quita los tres choques");
    let en_disco = Horario::cargar(&app.ruta).expect("the saved file");
    assert!(conflictos(&en_disco).is_empty(), "y el archivo guardado también quedó limpio");
}

#[test]
fn la_sugerencia_del_choque_mueve_la_clase_y_lo_guarda() {
    let (mut app, _dir) = app();
    app.horario = plan_sin_choques();
    app.historial = Historial::nuevo(PASOS_DE_DESHACER);
    let indice = app.horario.asignaturas.iter().position(|a| a.id == "a2").expect("a2 is in the plan");
    app.aplicar_leccion(Formulario::Leccion { id: Some("e2".into()), asignatura: indice, dia: 0, turno: 0, local: 1, nota: String::new() });

    let choque = conflictos(&app.horario).into_iter().find(|c| c.tipo == "docente").expect("el choque del docente");
    let sugerencia = choque.sugerencia.expect("el aviso trae una franja libre");
    assert!(sugerencia.texto.starts_with("Mover «"), "el botón dice qué mueve: {}", sugerencia.texto);
    assert!(app.mover_leccion(&sugerencia), "la clase se mueve a la franja sugerida");
    assert!(conflictos(&app.horario).is_empty(), "y el choque desaparece: {:?}", conflictos(&app.horario));
    let en_disco = Horario::cargar(&app.ruta).expect("the saved file");
    assert!(conflictos(&en_disco).is_empty(), "el archivo guardado también quedó limpio");

    app.deshacer();
    assert!(conflictos(&app.horario).iter().any(|c| c.tipo == "docente"), "deshacer devuelve el choque");
}

#[test]
fn la_sobrecarga_se_recalcula_al_cambiar_el_maximo() {
    let (mut app, _dir) = app();
    app.horario = plan_sin_choques();
    // Two lessons of two hours for the same teacher, against a ceiling of twenty.
    let carga = mailcraft_horario::analisis::carga(&app.horario);
    let docente = carga.filas.iter().find(|f| f.id == "p1").expect("the teacher of the plan");
    assert_eq!(docente.horas, 4);
    assert_eq!(docente.sobrecarga, 0);

    app.horario.umbral_semanal = 3;
    let carga = mailcraft_horario::analisis::carga(&app.horario);
    let docente = carga.filas.iter().find(|f| f.id == "p1").expect("the teacher of the plan");
    assert_eq!(docente.sobrecarga, 1, "una hora por encima del máximo");
    assert_eq!(carga.en_sobrecarga, 1);
}

#[test]
fn deshacer_devuelve_el_horario_como_estaba_y_lo_guarda() {
    let (mut app, _dir) = app();
    let antes = app.horario.profesores.len();
    app.aplicar_docente(Formulario::Docente {
        id: None,
        nombre: "MsC. Se Deshace".into(),
        categoria: 0,
        departamento: 0,
        correo: "deshacer@uho.edu.cu".into(),
        umbral: String::new(),
    });
    assert_eq!(app.horario.profesores.len(), antes + 1);
    assert_eq!(app.historial.etiqueta(), Some("Agregar docente"));

    app.deshacer();
    assert_eq!(app.horario.profesores.len(), antes, "volvió el claustro de antes");
    let en_disco = Horario::cargar(&app.ruta).expect("the saved file");
    assert_eq!(en_disco.profesores.len(), antes, "el archivo también volvió");

    let lecciones = app.horario.lecciones().len();
    let primera = app.horario.lecciones().first().cloned().expect("the example has lessons");
    app.aplicar_borrado(Borrado::Leccion(primera.id.clone(), "una clase".into()));
    assert_eq!(app.horario.lecciones().len(), lecciones - 1);
    app.deshacer();
    assert_eq!(app.horario.lecciones().len(), lecciones);
    assert!(app.horario.lecciones().iter().any(|l| l.id == primera.id));
}

#[test]
fn un_archivo_danado_se_abre_sin_escribir_encima() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let ruta = dir.path().join("horario.json");
    let roto = "{ roto ";
    std::fs::write(&ruta, roto).expect("write the damaged file");

    let mut app = HorarioApp::desde(ruta.clone());
    assert!(app.danado.is_some(), "the window knows the file is damaged");
    assert_eq!(std::fs::read_to_string(&ruta).expect("the damaged file"), roto);

    // Editing works, but nothing is written over the file.
    app.aplicar_docente(Formulario::Docente {
        id: None,
        nombre: "MsC. Sin Guardar".into(),
        categoria: 0,
        departamento: 0,
        correo: String::new(),
        umbral: String::new(),
    });
    assert_eq!(std::fs::read_to_string(&ruta).expect("the damaged file"), roto);
    assert!(app.aviso.is_some(), "the window says why it did not save");

    // Saying so starts a new plan and keeps the damaged file beside it.
    app.apartar_danado();
    assert!(app.danado.is_none());
    assert!(dir.path().join("horario.json.danado").exists(), "the damaged file is kept");
    let nuevo = Horario::cargar(&ruta).expect("the new plan on disk");
    assert!(nuevo.profesores.len() >= 10, "the plan on screen was written");
}

#[test]
fn la_copia_de_seguridad_devuelve_el_guardado_anterior() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let ruta = dir.path().join("horario.json");
    let mut horario = Horario::demo();
    horario.curso = "2025-2026".into();
    horario.guardar_seguro(&ruta).expect("the first save");
    horario.curso = "2026-2027".into();
    horario.guardar_seguro(&ruta).expect("the second save");
    std::fs::write(&ruta, "{ roto ").expect("damage the file");

    let mut app = HorarioApp::desde(ruta.clone());
    assert!(app.danado.is_some());
    app.usar_respaldo();
    assert!(app.danado.is_none(), "the file is readable again");
    assert_eq!(app.horario.curso, "2025-2026", "the copy is the save before the last one");
    let en_disco = Horario::cargar(&ruta).expect("the file reads again");
    assert_eq!(en_disco.curso, "2025-2026");
    assert!(dir.path().join("horario.json.danado").exists(), "the damaged file is kept");
}

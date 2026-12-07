// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pruebas del modelo del horario.

use crate::modelo::{Filtro, Horario, fecha_corta, lunes_de, nuevo_id, sumar_dias};

#[test]
fn el_ejemplo_trae_docentes_grupos_asignaturas_y_clases() {
    let horario = Horario::demo();
    assert_eq!(horario.profesores.len(), 10);
    assert_eq!(horario.grupos.len(), 6);
    assert_eq!(horario.asignaturas.len(), 21);
    assert!(horario.lecciones().len() > 20, "esperaba más de 20 clases, hay {}", horario.lecciones().len());
    assert!(horario.versiones.len() >= 2, "el ejemplo guarda dos versiones");
}

#[test]
fn toda_leccion_apunta_a_algo_que_existe() {
    let horario = Horario::demo();
    for leccion in horario.lecciones() {
        let asignatura = horario.asignatura(&leccion.asignatura);
        assert!(asignatura.is_some(), "asignatura inexistente: {}", leccion.asignatura);
        if let Some(asignatura) = asignatura {
            assert!(horario.grupo(&asignatura.grupo).is_some(), "grupo inexistente en {}", leccion.id);
        }
        assert!(horario.turno(&leccion.turno).is_some(), "franja inexistente: {}", leccion.turno);
        assert!((leccion.dia as usize) < 5, "día fuera de la semana: {}", leccion.dia);
    }
}

#[test]
fn las_semanas_salen_del_periodo_configurado() {
    let horario = Horario::demo();
    assert_eq!(horario.semanas(), 15);
}

#[test]
fn el_lunes_de_la_semana_se_calcula_bien() {
    assert_eq!(lunes_de("2026-09-07"), "2026-09-07");
    assert_eq!(lunes_de("2026-09-10"), "2026-09-07");
    assert_eq!(sumar_dias("2026-09-07", 14), "2026-09-21");
    assert_eq!(fecha_corta("2026-09-07"), "07/09/2026");
}

#[test]
fn los_identificadores_nuevos_no_se_repiten() {
    let primero = nuevo_id("e");
    let segundo = nuevo_id("e");
    assert_ne!(primero, segundo);
}

#[test]
fn los_filtros_devuelven_lo_que_toca() {
    let horario = Horario::demo();
    let todos = horario.filtrar(&Filtro::Todo);
    assert_eq!(todos.len(), horario.lecciones().len());

    let docentes: Vec<&str> = horario.asignaturas.iter().filter_map(|a| a.profesor.as_deref()).collect();
    let docente = docentes.first().copied().unwrap_or("p1");
    let suyas = horario.filtrar(&Filtro::Profesor(docente.to_string()));
    assert!(!suyas.is_empty(), "un docente con asignaturas debe tener clases");
    assert!(suyas.len() <= todos.len());
    for leccion in &suyas {
        assert_eq!(horario.asignatura(&leccion.asignatura).and_then(|a| a.profesor.clone()).as_deref(), Some(docente));
    }

    let tercero = horario.filtrar(&Filtro::Ano(3));
    assert!(!tercero.is_empty(), "el ejemplo tiene clases de 3er año");
    for leccion in &tercero {
        let grupo = horario.asignatura(&leccion.asignatura).and_then(|a| horario.grupo(&a.grupo));
        assert_eq!(grupo.map(|g| g.ano), Some(3));
    }

    let carrera = horario.filtrar(&Filtro::Carrera("Ingeniería Informática".to_string()));
    assert!(!carrera.is_empty());
    let materia = horario.filtrar(&Filtro::Asignatura("a2".to_string()));
    assert!(materia.iter().all(|l| l.asignatura == "a2"));
    assert!(horario.titulo(&Filtro::Asignatura("a2".to_string())).starts_with("Asignatura:"));
}

#[test]
fn las_versiones_se_crean_comparan_y_restauran() {
    let mut horario = Horario::demo();
    let activa = horario.activa().map(|v| v.id.clone()).unwrap_or_default();
    let clases_antes = horario.lecciones().len();

    let nueva = horario.crear_version("Propuesta de prueba", "nota");
    assert_eq!(horario.activa.as_str(), nueva.as_str());
    assert_eq!(horario.versiones.len(), 3);
    assert_eq!(horario.lecciones().len(), clases_antes, "la copia empieza igual que la activa");

    if let Some(version) = horario.activa_mut() {
        version.lecciones.pop();
    }
    let diferencia = horario.comparar(&nueva, &activa).expect("las dos versiones existen");
    assert_eq!(diferencia.agregadas.len(), 1, "la versión original tiene una clase más");

    let restaurada = horario.restaurar_version(&activa).expect("restaurar la versión original");
    assert!(horario.versiones.iter().any(|v| v.id == restaurada));
    assert_eq!(horario.lecciones().len(), clases_antes);

    assert!(horario.eliminar_version(&activa).is_ok());
    assert_eq!(horario.versiones.len(), 3);
    while horario.versiones.len() > 1 {
        let id = horario.versiones.first().map(|v| v.id.clone()).unwrap_or_default();
        let _ = horario.eliminar_version(&id);
    }
    assert!(horario.eliminar_version(&horario.activa.clone()).is_err(), "no se puede borrar la última versión");
}

#[test]
fn el_horario_se_guarda_y_se_vuelve_a_leer() {
    let horario = Horario::demo();
    let ruta = std::env::temp_dir().join(format!("{}.json", nuevo_id("horario")));
    horario.guardar(&ruta).expect("escribir el horario");
    let leido = Horario::cargar(&ruta).expect("leer el horario");
    let _ = std::fs::remove_file(&ruta);
    assert_eq!(leido.profesores, horario.profesores);
    assert_eq!(leido.lecciones(), horario.lecciones());
    assert_eq!(leido.activa, horario.activa);
}

#[test]
fn un_json_incompleto_se_normaliza() {
    let ruta = std::env::temp_dir().join(format!("{}.json", nuevo_id("horario")));
    std::fs::write(&ruta, r#"{"esquema":1,"curso":"2026-2027"}"#).expect("escribir el json mínimo");
    let resultado = Horario::cargar(&ruta);
    let _ = std::fs::remove_file(&ruta);
    assert!(resultado.is_err(), "un json sin las colecciones no es un horario");
}

// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pruebas del modelo del horario.

use std::path::PathBuf;

use crate::modelo::{Apertura, Filtro, Historial, Horario, abrir, fecha_corta, lunes_de, nuevo_id, ruta_respaldo, sumar_dias};

fn carpeta_de_prueba() -> PathBuf {
    let carpeta = std::env::temp_dir().join(nuevo_id("horario-prueba"));
    let _ = std::fs::create_dir_all(&carpeta);
    carpeta
}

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
fn un_archivo_danado_no_se_toca_al_abrirlo() {
    let carpeta = carpeta_de_prueba();
    let ruta = carpeta.join("horario.json");
    let roto = "{ esto no es un horario ";
    std::fs::write(&ruta, roto).expect("escribir el archivo dañado");

    match abrir(&ruta) {
        Apertura::Danado(mensaje) => assert!(!mensaje.is_empty(), "el motivo del fallo"),
        otro => panic!("esperaba un archivo dañado, llegó {otro:?}"),
    }
    assert_eq!(std::fs::read_to_string(&ruta).expect("el archivo sigue ahí"), roto);

    let apartado = Horario::apartar(&ruta).expect("apartar el dañado");
    assert!(!ruta.exists(), "el archivo dañado ya no ocupa su nombre");
    assert_eq!(std::fs::read_to_string(&apartado).expect("el dañado apartado"), roto);
    assert_eq!(abrir(&ruta), Apertura::Nueva, "sin archivo se empieza de nuevo");
    let _ = std::fs::remove_dir_all(&carpeta);
}

#[test]
fn cada_guardado_deja_el_anterior_como_copia() {
    let carpeta = carpeta_de_prueba();
    let ruta = carpeta.join("horario.json");
    let mut horario = Horario::demo();

    horario.guardar_seguro(&ruta).expect("el primer guardado");
    assert!(!ruta_respaldo(&ruta).exists(), "el primer guardado no tiene anterior");

    horario.curso = "2027-2028".to_string();
    horario.guardar_seguro(&ruta).expect("el segundo guardado");
    assert!(ruta_respaldo(&ruta).exists(), "el segundo guardado guarda el primero");

    let actual = Horario::cargar(&ruta).expect("el archivo nuevo");
    assert_eq!(actual.curso, "2027-2028");
    let copia = Horario::cargar_respaldo(&ruta).expect("la copia de seguridad");
    assert_eq!(copia.curso, "2026-2027");
    assert!(!carpeta.join("horario.json.tmp").exists(), "el archivo temporal no se queda");
    let _ = std::fs::remove_dir_all(&carpeta);
}

#[test]
fn el_historial_devuelve_el_estado_anterior_y_respeta_el_limite() {
    let mut horario = Horario::demo();
    let mut historial = Historial::nuevo(3);
    assert!(!historial.puede_deshacer());
    assert_eq!(historial.etiqueta(), None);

    let antes = horario.profesores.len();
    let modelo = horario.profesores.first().cloned().expect("el ejemplo trae docentes");
    for paso in 0..5 {
        historial.registrar(&format!("paso {paso}"), &horario);
        let mut copia = modelo.clone();
        copia.id = nuevo_id("p");
        horario.profesores.push(copia);
    }
    assert_eq!(horario.profesores.len(), antes + 5);
    assert_eq!(historial.pasos(), 3, "solo se recuerdan los últimos tres cambios");
    assert_eq!(historial.etiqueta(), Some("paso 4"));

    let vuelta = historial.deshacer().expect("un paso");
    assert_eq!(vuelta.etiqueta, "paso 4");
    assert_eq!(vuelta.horario.profesores.len(), antes + 4);
    assert_eq!(historial.etiqueta(), Some("paso 3"));
}

#[test]
fn un_json_incompleto_se_normaliza() {
    let ruta = std::env::temp_dir().join(format!("{}.json", nuevo_id("horario")));
    std::fs::write(&ruta, r#"{"esquema":1,"curso":"2026-2027"}"#).expect("escribir el json mínimo");
    let resultado = Horario::cargar(&ruta);
    let _ = std::fs::remove_file(&ruta);
    assert!(resultado.is_err(), "un json sin las colecciones no es un horario");
}

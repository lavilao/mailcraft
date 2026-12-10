// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pruebas del análisis del horario.

use crate::analisis::{EstadoCarga, carga, conflictos, generar, indicadores};
use crate::modelo::{Horario, Leccion, Turno};

/// Un horario de dos clases de la misma materia, con las franjas que la prueba decida.
fn plan(turnos: Vec<Turno>, lecciones: Vec<Leccion>) -> Horario {
    let mut horario = Horario::demo();
    horario.turnos = turnos;
    horario.asignaturas.retain(|a| a.id == "a1" || a.id == "a2");
    for asignatura in &mut horario.asignaturas {
        let suyas: Vec<&Leccion> = lecciones.iter().filter(|l| l.asignatura == asignatura.id).collect();
        asignatura.profesor = Some("p1".to_string());
        asignatura.grupo = "g1".to_string();
        asignatura.encuentros = u32::try_from(suyas.len()).unwrap_or(1);
        asignatura.local_preferido = suyas.first().and_then(|l| l.local.clone());
    }
    if let Some(version) = horario.activa_mut() {
        version.lecciones = lecciones;
    }
    horario
}

fn clase(id: &str, asignatura: &str, dia: u8, turno: &str, local: Option<&str>) -> Leccion {
    Leccion {
        id: id.to_string(),
        asignatura: asignatura.to_string(),
        dia,
        turno: turno.to_string(),
        local: local.map(str::to_string),
        nota: String::new(),
    }
}

fn turnos() -> Vec<Turno> {
    vec![Turno::nuevo("t1", "08:00", "09:40", 2), Turno::nuevo("t9", "09:00", "10:40", 2)]
}

fn fila_de(horario: &Horario, id: &str) -> Option<crate::analisis::FilaCarga> {
    carga(horario).filas.into_iter().find(|f| f.id == id)
}

#[test]
fn dos_clases_que_se_cruzan_en_el_reloj_chocan_aunque_sean_franjas_distintas() {
    let horario = plan(turnos(), vec![clase("e1", "a1", 0, "t1", Some("l1")), clase("e2", "a2", 0, "t9", Some("l1"))]);
    let conflictos = conflictos(&horario);

    let docente: Vec<_> = conflictos.iter().filter(|c| c.tipo == "docente").collect();
    assert_eq!(docente.len(), 1, "un choque por docente: {conflictos:?}");
    let texto = &docente[0].detalle;
    assert!(texto.contains("08:00–09:40") && texto.contains("09:00–10:40"), "dice a qué hora choca: {texto}");
    assert!(texto.contains("Matemática Discreta") && texto.contains("Programación I"), "dice qué clases chocan: {texto}");
    assert_eq!(docente[0].lecciones, vec!["e1".to_string(), "e2".to_string()], "señala las dos lecciones");

    let grupo: Vec<_> = conflictos.iter().filter(|c| c.tipo == "grupo").collect();
    assert_eq!(grupo.len(), 1, "un choque por grupo: {conflictos:?}");
    assert!(grupo[0].detalle.contains("1ro Informática"), "nombra el grupo: {}", grupo[0].detalle);

    let local: Vec<_> = conflictos.iter().filter(|c| c.tipo == "local").collect();
    assert_eq!(local.len(), 1, "un choque por local: {conflictos:?}");
    assert!(local[0].detalle.contains("Aula 12"), "nombra el local: {}", local[0].detalle);
    assert!(conflictos.iter().filter(|c| matches!(c.tipo, "docente" | "grupo" | "local")).all(|c| c.es_error()));
}

#[test]
fn una_clase_que_acaba_cuando_empieza_la_otra_no_es_un_choque() {
    let turnos = vec![Turno::nuevo("t1", "08:00", "09:40", 2), Turno::nuevo("t2", "09:40", "11:20", 2)];
    let horario = plan(turnos, vec![clase("e1", "a1", 0, "t1", Some("l1")), clase("e2", "a2", 0, "t2", Some("l1"))]);
    let choques: Vec<_> = conflictos(&horario).into_iter().filter(|c| matches!(c.tipo, "docente" | "grupo" | "local")).collect();
    assert!(choques.is_empty(), "el final de una franja es el inicio de la otra: {choques:?}");
}

#[test]
fn la_misma_hora_en_otro_dia_no_choca() {
    let horario = plan(turnos(), vec![clase("e1", "a1", 0, "t1", Some("l1")), clase("e2", "a2", 2, "t1", Some("l1"))]);
    let choques: Vec<_> = conflictos(&horario).into_iter().filter(|c| matches!(c.tipo, "docente" | "grupo" | "local")).collect();
    assert!(choques.is_empty(), "lunes y miércoles no se pisan: {choques:?}");
}

#[test]
fn tres_clases_encadenadas_son_un_solo_choque() {
    let turnos = vec![Turno::nuevo("t1", "08:00", "09:40", 2), Turno::nuevo("t9", "09:00", "10:40", 2), Turno::nuevo("t8", "10:00", "11:40", 2)];
    let horario = plan(turnos, vec![clase("e1", "a1", 0, "t1", None), clase("e2", "a2", 0, "t9", None), clase("e3", "a1", 0, "t8", None)]);
    let docente: Vec<_> = conflictos(&horario).into_iter().filter(|c| c.tipo == "docente").collect();
    assert_eq!(docente.len(), 1, "las tres son el mismo choque: {docente:?}");
    assert_eq!(docente.first().map(|c| c.lecciones.len()), Some(3));
}

#[test]
fn el_choque_trae_una_franja_libre_y_mover_ahi_lo_resuelve() {
    let turnos = vec![Turno::nuevo("t1", "08:00", "09:40", 2), Turno::nuevo("t2", "09:40", "11:20", 2)];
    let horario = plan(turnos, vec![clase("e1", "a1", 0, "t1", Some("l1")), clase("e2", "a2", 0, "t1", Some("l2"))]);
    let docente = conflictos(&horario).into_iter().find(|c| c.tipo == "docente").expect("el choque del docente");
    let sugerencia = docente.sugerencia.expect("el aviso trae una franja libre");
    assert!(sugerencia.texto.starts_with("Mover «"), "dice que se mueve una clase: {}", sugerencia.texto);
    assert!(sugerencia.texto.contains("–"), "y a qué hora: {}", sugerencia.texto);
    assert!(sugerencia.dia != 0 || sugerencia.turno != "t1", "no propone la misma hora: {sugerencia:?}");

    let mut movido = horario.clone();
    if let Some(version) = movido.activa_mut()
        && let Some(slot) = version.lecciones.iter_mut().find(|l| l.id == sugerencia.leccion)
    {
        slot.dia = sugerencia.dia;
        slot.turno = sugerencia.turno.clone();
    }
    let choques: Vec<_> = conflictos(&movido).into_iter().filter(|c| matches!(c.tipo, "docente" | "grupo" | "local" | "disponibilidad")).collect();
    assert!(choques.is_empty(), "la franja sugerida resuelve el choque: {choques:?}");
}

#[test]
fn la_franja_sugerida_respeta_la_disponibilidad_del_docente() {
    let turnos = vec![Turno::nuevo("t1", "08:00", "09:40", 2), Turno::nuevo("t2", "09:40", "11:20", 2)];
    let mut horario = plan(turnos, vec![clase("e1", "a1", 0, "t1", Some("l1")), clase("e2", "a2", 0, "t1", Some("l2"))]);
    // Every candidate but Thursday's second slot is declared unavailable, so only that one is left.
    let bloqueos: Vec<String> =
        (0..5u8).flat_map(|dia| ["t1", "t2"].into_iter().map(move |turno| format!("{dia}|{turno}"))).filter(|bloqueo| bloqueo != "3|t2").collect();
    if let Some(docente) = horario.profesores.iter_mut().find(|p| p.id == "p1") {
        docente.bloqueos = bloqueos;
    }
    let docente = conflictos(&horario).into_iter().find(|c| c.tipo == "docente").expect("el choque del docente");
    let sugerencia = docente.sugerencia.expect("queda una franja libre");
    assert_eq!((sugerencia.dia, sugerencia.turno.as_str()), (3, "t2"), "solo propone la que el docente tiene libre: {sugerencia:?}");
    assert!(sugerencia.texto.contains("jueves"), "y la nombra: {}", sugerencia.texto);
}

#[test]
fn el_maximo_separa_el_limite_de_la_sobrecarga() {
    let lecciones = vec![clase("e1", "a1", 0, "t1", None), clase("e2", "a1", 1, "t1", None)];
    let mut horario = plan(vec![Turno::nuevo("t1", "08:00", "09:40", 2)], lecciones);
    let horas = fila_de(&horario, "p1").map(|f| f.horas).unwrap_or(0);
    assert_eq!(horas, 4, "dos encuentros de dos horas");

    // Justo en el máximo no es sobrecarga.
    horario.umbral_semanal = horas;
    let fila = fila_de(&horario, "p1").expect("la fila del docente");
    assert_eq!(fila.umbral, horas);
    assert_eq!(fila.sobrecarga, 0);
    assert_eq!(fila.estado, EstadoCarga::Limite);

    // Una hora por encima ya lo es, y se dice por cuánto.
    horario.umbral_semanal = horas - 1;
    let fila = fila_de(&horario, "p1").expect("la fila del docente");
    assert_eq!(fila.sobrecarga, 1);
    assert_eq!(fila.estado, EstadoCarga::Sobrecarga);

    // Un umbral propio del docente manda sobre el general.
    horario.umbral_semanal = 20;
    if let Some(docente) = horario.profesores.iter_mut().find(|p| p.id == "p1") {
        docente.umbral = Some(2);
    }
    let fila = fila_de(&horario, "p1").expect("la fila del docente");
    assert_eq!(fila.umbral, 2);
    assert_eq!(fila.sobrecarga, 2);

    // Y por debajo del máximo no hay nada que avisar.
    if let Some(docente) = horario.profesores.iter_mut().find(|p| p.id == "p1") {
        docente.umbral = None;
    }
    horario.umbral_semanal = 30;
    let fila = fila_de(&horario, "p1").expect("la fila del docente");
    assert_eq!(fila.estado, EstadoCarga::Normal);
    assert_eq!(fila.sobrecarga, 0);
}

#[test]
fn el_ejemplo_trae_un_conflicto_de_docente_y_cobertura_pendiente() {
    let horario = Horario::demo();
    let conflictos = conflictos(&horario);
    let docente: Vec<_> = conflictos.iter().filter(|c| c.tipo == "docente").collect();
    assert_eq!(docente.len(), 1, "el ejemplo tiene un conflicto de docente deliberado");
    assert!(docente.first().is_some_and(|c| c.es_error()));
    assert!(conflictos.iter().any(|c| c.tipo == "cobertura" && c.es_error()));
    assert!(conflictos.iter().any(|c| c.tipo == "encuentros" && !c.es_error()));
    // Los errores van antes que los avisos.
    let primer_aviso = conflictos.iter().position(|c| !c.es_error()).unwrap_or(conflictos.len());
    assert!(conflictos[..primer_aviso].iter().all(|c| c.es_error()));
}

#[test]
fn la_carga_suma_las_horas_del_horario() {
    let horario = Horario::demo();
    let carga = carga(&horario);
    let indicadores = indicadores(&horario);
    assert_eq!(carga.filas.len(), horario.profesores.len());
    assert_eq!(carga.total_horas, indicadores.horas_semana);
    assert_eq!(carga.semanas, horario.semanas());
    for fila in &carga.filas {
        assert_eq!(fila.horas_periodo, fila.horas * carga.semanas);
        assert_eq!(fila.sobrecarga, fila.horas.saturating_sub(fila.umbral));
        match fila.estado {
            EstadoCarga::Sobrecarga => assert!(fila.sobrecarga > 0),
            EstadoCarga::Limite => assert_eq!(fila.horas, fila.umbral),
            EstadoCarga::Normal => assert!(fila.horas < fila.umbral),
        }
    }
    // El ejemplo deja a un docente con más carga que su umbral.
    assert!(carga.en_sobrecarga >= 1, "esperaba al menos un docente en sobrecarga");
    assert!(carga.promedio > 0.0);
    assert!(carga.desviacion_media >= 0.0);
}

#[test]
fn los_indicadores_cuadran_con_el_horario() {
    let horario = Horario::demo();
    let indicadores = indicadores(&horario);
    assert_eq!(indicadores.profesores, horario.profesores.len());
    assert_eq!(indicadores.grupos, horario.grupos.len());
    assert_eq!(indicadores.lecciones, horario.lecciones().len());
    assert!(indicadores.cobertura < 100, "el ejemplo tiene asignaturas sin docente");
    assert_eq!(indicadores.errores, conflictos(&horario).iter().filter(|c| c.es_error()).count());
}

#[test]
fn generar_completa_sin_crear_choques() {
    let horario = Horario::demo();
    let propuesta = generar(&horario, true);
    assert!(propuesta.colocadas >= horario.lecciones().len() - 1);
    assert!(propuesta.lecciones.len() >= horario.lecciones().len());

    let mut generado = horario.clone();
    if let Some(version) = generado.activa_mut() {
        version.lecciones = propuesta.lecciones.clone();
    }
    let choques: Vec<_> = conflictos(&generado).into_iter().filter(|c| matches!(c.tipo, "docente" | "grupo" | "local" | "disponibilidad")).collect();
    assert!(choques.is_empty(), "la generación no debe crear choques: {choques:?}");

    // Todas las asignaturas con docente y encuentros quedan completas.
    for asignatura in horario.asignaturas.iter().filter(|a| a.profesor.is_some()) {
        let colocadas = propuesta.lecciones.iter().filter(|l| l.asignatura == asignatura.id).count();
        assert_eq!(u32::try_from(colocadas).unwrap_or(0), asignatura.encuentros, "«{}» quedó incompleta", asignatura.nombre);
    }
    assert!(propuesta.no_colocadas.is_empty(), "no debería quedar nada sin colocar");
}

#[test]
fn generar_sin_rehacer_conserva_lo_que_ya_estaba() {
    let horario = Horario::demo();
    let antes = horario.lecciones().to_vec();
    let propuesta = generar(&horario, false);
    for leccion in &antes {
        assert!(propuesta.lecciones.iter().any(|l| l.id == leccion.id), "la lección {} desapareció", leccion.id);
    }
}

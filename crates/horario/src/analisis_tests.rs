// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pruebas del análisis del horario.

use crate::analisis::{EstadoCarga, carga, conflictos, generar, indicadores};
use crate::modelo::Horario;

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

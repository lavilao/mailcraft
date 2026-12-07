// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! `horario-uho`: generador de horarios docentes de la Universidad de Holguín.
//!
//! Uso:
//! ```text
//! horario-uho [--datos horario.json] <comando> [opciones]
//!
//!   demo                        escribe un horario de ejemplo
//!   resumen                     conflictos, cobertura y carga docente
//!   generar [--rehacer]         propone un horario y lo guarda
//!   exportar-html [--salida f]  página HTML visual del horario
//!   exportar-ics  [--salida f]  calendario iCalendar para el teléfono
//!   correo                      el mensaje para el correo del centro
//!
//! opciones comunes:
//!   --filtro todo|profesor:ID|grupo:ID|ano:N|asignatura:ID|carrera:TEXTO
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mailcraft_horario::analisis::{EstadoCarga, carga, conflictos, generar, indicadores};
use mailcraft_horario::exportar::{correo, enlace_mailto, html, ics, nombre_archivo};
use mailcraft_horario::modelo::{Filtro, Horario};

const USO: &str = "\
horario-uho — Generador de horarios docentes de la Universidad de Holguín (MAIPA)

  horario-uho [--datos horario.json] <comando> [--filtro FILTRO] [--salida RUTA]

  demo                        escribe un horario de ejemplo en --datos
  resumen                     conflictos, cobertura y carga docente
  generar [--rehacer]         completa (o rehace) el horario y lo guarda
  exportar-html [--salida f]  página HTML visual, autónoma
  exportar-ics  [--salida f]  calendario iCalendar (teléfono o correo)
  correo                      mensaje para el correo del centro + enlace mailto
  ayuda                       esta ayuda

  --filtro todo | profesor:ID | grupo:ID | ano:N | asignatura:ID | carrera:TEXTO";

enum Salida {
    Uso(String),
    Fallo(String),
}

impl From<String> for Salida {
    fn from(mensaje: String) -> Self {
        Salida::Fallo(mensaje)
    }
}

fn main() -> ExitCode {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    match ejecutar(&argumentos) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Salida::Uso(mensaje)) => {
            eprintln!("{mensaje}\n\n{USO}");
            ExitCode::from(2)
        }
        Err(Salida::Fallo(mensaje)) => {
            eprintln!("error: {mensaje}");
            ExitCode::FAILURE
        }
    }
}

fn ejecutar(argumentos: &[String]) -> Result<(), Salida> {
    let mut datos = PathBuf::from("horario.json");
    let mut salida: Option<PathBuf> = None;
    let mut filtro = Filtro::Todo;
    let mut rehacer = false;
    let mut comando: Option<String> = None;

    let mut i = 0;
    while i < argumentos.len() {
        let argumento = argumentos.get(i).map(String::as_str).unwrap_or("");
        match argumento {
            "--datos" => datos = PathBuf::from(valor(argumentos, &mut i, "--datos")?),
            "--salida" => salida = Some(PathBuf::from(valor(argumentos, &mut i, "--salida")?)),
            "--filtro" => filtro = Filtro::desde_texto(&valor(argumentos, &mut i, "--filtro")?),
            "--rehacer" => rehacer = true,
            "--ayuda" | "-h" | "ayuda" => {
                println!("{USO}");
                return Ok(());
            }
            otro if otro.starts_with('-') => return Err(Salida::Uso(format!("opción desconocida: {otro}"))),
            otro => {
                if comando.is_some() {
                    return Err(Salida::Uso(format!("no entiendo «{otro}»: ya hay un comando")));
                }
                comando = Some(otro.to_string());
            }
        }
        i += 1;
    }

    let Some(comando) = comando else {
        return Err(Salida::Uso("falta el comando".into()));
    };

    if comando == "demo" {
        let horario = Horario::demo();
        horario.guardar(&datos).map_err(|e| format!("{}: {e}", datos.display()))?;
        println!("Horario de ejemplo escrito en {} ({} clases).", datos.display(), horario.lecciones().len());
        return Ok(());
    }

    let mut horario = cargar_o_crear(&datos)?;

    match comando.as_str() {
        "resumen" => {
            resumen(&horario);
            Ok(())
        }
        "generar" => {
            let propuesta = generar(&horario, rehacer);
            let colocadas = propuesta.colocadas;
            let horas = propuesta.horas_nuevas;
            let faltantes = propuesta.no_colocadas.clone();
            if let Some(version) = horario.activa_mut() {
                version.lecciones = propuesta.lecciones;
            }
            horario.tocar();
            horario.guardar(&datos).map_err(|e| format!("{}: {e}", datos.display()))?;
            println!("Generación terminada: {colocadas} clase(s) nueva(s), {horas} h añadidas.");
            for pendiente in faltantes {
                println!("  · {} ({}): faltan {} — {}", pendiente.asignatura, pendiente.grupo, pendiente.faltan, pendiente.motivo);
            }
            Ok(())
        }
        "exportar-html" => {
            let ruta = salida.unwrap_or_else(|| PathBuf::from(nombre_archivo(&horario, &filtro, "html")));
            std::fs::write(&ruta, html(&horario, &filtro)).map_err(|e| format!("{}: {e}", ruta.display()))?;
            println!("Horario en HTML escrito en {}", ruta.display());
            Ok(())
        }
        "exportar-ics" => {
            let ruta = salida.unwrap_or_else(|| PathBuf::from(nombre_archivo(&horario, &filtro, "ics")));
            std::fs::write(&ruta, ics(&horario, &filtro)).map_err(|e| format!("{}: {e}", ruta.display()))?;
            println!("Calendario escrito en {}", ruta.display());
            Ok(())
        }
        "correo" => {
            let mensaje = correo(&horario, &filtro);
            println!("Para: {}\nAsunto: {}\n", mensaje.destinatario, mensaje.asunto);
            println!("{}", mensaje.cuerpo);
            println!("\nEnlace: {}", enlace_mailto(&mensaje));
            Ok(())
        }
        otro => Err(Salida::Uso(format!("comando desconocido: {otro}"))),
    }
}

fn valor(argumentos: &[String], i: &mut usize, opcion: &str) -> Result<String, Salida> {
    *i += 1;
    argumentos.get(*i).cloned().ok_or_else(|| Salida::Uso(format!("{opcion} necesita un valor")))
}

fn cargar_o_crear(ruta: &Path) -> Result<Horario, Salida> {
    if ruta.exists() {
        return Horario::cargar(ruta).map_err(|e| format!("{}: {e}", ruta.display()).into());
    }
    let horario = Horario::demo();
    horario.guardar(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    println!("No había horario en {}: se creó uno de ejemplo.", ruta.display());
    Ok(horario)
}

fn resumen(horario: &Horario) {
    let indicadores = indicadores(horario);
    let conflictos = conflictos(horario);
    let carga = carga(horario);

    println!("{} · {} · Versión: {}", horario.curso, horario.facultad, horario.activa().map(|v| v.nombre.as_str()).unwrap_or("sin versión"));
    println!(
        "{} clases · {} h frente a grupo · cobertura {} % ({} de {} asignaturas) · {} semanas",
        indicadores.lecciones, indicadores.horas_semana, indicadores.cobertura, indicadores.con_docente, indicadores.asignaturas, indicadores.semanas
    );
    println!(
        "{} conflicto(s) · {} aviso(s) · {} docente(s) en sobrecarga ({} h/semana)",
        indicadores.errores, indicadores.avisos, indicadores.docentes_sobrecarga, indicadores.sobrecarga_total
    );

    if !conflictos.is_empty() {
        println!("\nConflictos y avisos:");
        for conflicto in &conflictos {
            println!("  [{}] {} — {}", if conflicto.es_error() { "!" } else { "·" }, conflicto.titulo, conflicto.detalle);
        }
    }

    println!("\nCarga docente (horas/semana frente a grupo):");
    println!("  {:<38} {:>6} {:>6} {:>8} {:>8}", "Docente", "Horas", "Umbral", "Sobrecarga", "Estado");
    for fila in &carga.filas {
        let estado = match fila.estado {
            EstadoCarga::Normal => "normal",
            EstadoCarga::Limite => "en el umbral",
            EstadoCarga::Sobrecarga => "sobrecarga",
        };
        println!("  {:<38} {:>6} {:>6} {:>10} {:>8}", fila.nombre, fila.horas, fila.umbral, fila.sobrecarga, estado);
    }
    println!("\n  Total {} h · promedio {:.1} h · desviación media {:.1} h", carga.total_horas, carga.promedio, carga.desviacion_media);
}

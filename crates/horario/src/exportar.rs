// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Publicación del horario: una página HTML visual y autónoma, un calendario iCalendar y el
//! borrador del mensaje para el correo del centro.
//!
//! El HTML no lleva recursos externos: se abre en cualquier teléfono, se imprime en A4 horizontal
//! y se puede publicar en el sitio de la facultad. El `.ics` lleva una serie semanal por clase,
//! con el período del semestre, y se importa en el calendario del teléfono o del correo.

use crate::modelo::{DIAS, Filtro, Horario, Leccion, dias_desde_1970, fecha_corta, hoy_iso, lunes_de, sumar_dias};

/// Texto seguro para HTML.
pub fn escapar(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    for caracter in texto.chars() {
        match caracter {
            '&' => salida.push_str("&amp;"),
            '<' => salida.push_str("&lt;"),
            '>' => salida.push_str("&gt;"),
            '"' => salida.push_str("&quot;"),
            '\'' => salida.push_str("&#39;"),
            otro => salida.push(otro),
        }
    }
    salida
}

fn horas_de(horario: &Horario, lecciones: &[Leccion]) -> u32 {
    lecciones.iter().map(|l| horario.carga_por_turno(&l.turno)).sum()
}

fn docentes_distintos(horario: &Horario, lecciones: &[Leccion]) -> usize {
    let mut nombres: Vec<String> = lecciones.iter().map(|l| horario.etiqueta(l).profesor).collect();
    nombres.sort();
    nombres.dedup();
    nombres.len()
}

/// Nombre de archivo para una exportación: `horario-docente-dayana-aguilera-2026-2027.html`.
pub fn nombre_archivo(horario: &Horario, filtro: &Filtro, extension: &str) -> String {
    format!("horario-{}-{}.{}", slug(&horario.titulo(filtro)), slug(&horario.curso), extension)
}

fn slug(texto: &str) -> String {
    let mut salida = String::new();
    let mut guion = false;
    for caracter in texto.chars().flat_map(char::to_lowercase) {
        let plano = match caracter {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            otro => otro,
        };
        if plano.is_ascii_alphanumeric() {
            salida.push(plano);
            guion = false;
        } else if !guion && !salida.is_empty() {
            salida.push('-');
            guion = true;
        }
    }
    while salida.ends_with('-') {
        salida.pop();
    }
    if salida.len() > 60 {
        salida.truncate(60);
        while salida.ends_with('-') {
            salida.pop();
        }
    }
    salida
}

/* ------------------------------------------------------------------ */
/* Página HTML                                                        */
/* ------------------------------------------------------------------ */

/// Documento HTML completo, sin recursos externos, con la semana y el detalle de clases.
pub fn html(horario: &Horario, filtro: &Filtro) -> String {
    let lecciones = horario.filtrar(filtro);
    let titulo = horario.titulo(filtro);
    let semanas = horario.semanas();
    let horas = horas_de(horario, &lecciones);
    let docentes = docentes_distintos(horario, &lecciones);
    let generado = fecha_corta(&hoy_iso());

    let mut filas = String::new();
    for turno in &horario.turnos {
        filas.push_str(&format!(
            "<tr><th scope=\"row\"><span class=\"hora\">{}</span><span class=\"hora__fin\">{}</span></th>",
            escapar(&turno.inicio),
            escapar(&turno.fin)
        ));
        for (dia, nombre) in DIAS.iter().enumerate() {
            let celda: Vec<String> = lecciones
                .iter()
                .filter(|leccion| leccion.dia as usize == dia && leccion.turno == turno.id)
                .map(|leccion| {
                    let e = horario.etiqueta(leccion);
                    format!(
                        "<article class=\"clase\"><p class=\"clase__titulo\">{}</p><p class=\"clase__meta\">{} · {}</p><p class=\"clase__meta\">{}</p><p class=\"clase__meta\">{}</p></article>",
                        escapar(&e.asignatura),
                        escapar(&e.grupo),
                        escapar(&e.tipo),
                        escapar(&e.profesor),
                        escapar(&e.local)
                    )
                })
                .collect();
            let contenido = if celda.is_empty() { "<p class=\"vacio\">—</p>".to_string() } else { celda.join("") };
            filas.push_str(&format!("<td data-dia=\"{nombre}\">{contenido}</td>"));
        }
        filas.push_str("</tr>");
    }

    let mut detalle = String::new();
    for leccion in &lecciones {
        let e = horario.etiqueta(leccion);
        detalle.push_str(&format!(
            "<tr><td>{}</td><td>{}–{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escapar(&e.dia),
            escapar(&e.inicio),
            escapar(&e.fin),
            escapar(&e.asignatura),
            escapar(&e.tipo),
            escapar(&e.grupo),
            escapar(&e.profesor),
            escapar(&e.local)
        ));
    }
    if detalle.is_empty() {
        detalle.push_str("<tr><td colspan=\"7\">No hay clases programadas para esta selección.</td></tr>");
    }

    format!(
        r#"<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Generador de horarios UHO (MAIPA)">
<title>Horario · {titulo} · Universidad de Holguín</title>
<style>
  :root {{ --azul:#222e58; --verde:#92b921; --tinta:#1b2334; --tenue:#545f78; --borde:#d7dce8; --suave:#eef1f8; }}
  * {{ box-sizing: border-box; }}
  body {{ margin:0; font-family:"Open Sans","Segoe UI",system-ui,sans-serif; color:var(--tinta); background:#f4f6fa; line-height:1.5; font-size:17px; }}
  .cabecera {{ background:var(--azul); color:#fff; padding:1.1rem 1.4rem; border-bottom:6px solid var(--verde); }}
  .cabecera p {{ margin:0; }}
  .cabecera .uni {{ font-size:.85rem; letter-spacing:.14em; text-transform:uppercase; color:var(--verde); }}
  .cabecera h1 {{ margin:.15rem 0 0; font-size:1.6rem; text-transform:uppercase; letter-spacing:.03em; font-family:"Oswald","Arial Narrow",sans-serif; }}
  .cabecera .sub {{ font-size:.85rem; color:#cfd6e8; }}
  main {{ max-width:1400px; margin:0 auto; padding:1.3rem 1.4rem 3rem; }}
  h2 {{ font-family:"Oswald","Arial Narrow",sans-serif; text-transform:uppercase; letter-spacing:.05em; font-size:1.15rem; color:var(--azul); margin:1.6rem 0 .6rem; }}
  h2:first-of-type {{ margin-top:0; }}
  .meta {{ color:var(--tenue); font-size:.9rem; }}
  .datos {{ display:flex; flex-wrap:wrap; gap:.6rem; margin:.9rem 0 0; }}
  .dato {{ background:#fff; border:1px solid var(--borde); border-left:5px solid var(--verde); border-radius:10px; padding:.5rem .8rem; }}
  .dato strong {{ display:block; font-size:1.35rem; color:var(--azul); }}
  .dato span {{ font-size:.72rem; text-transform:uppercase; letter-spacing:.05em; color:var(--tenue); }}
  table {{ width:100%; border-collapse:collapse; background:#fff; }}
  .horario {{ table-layout:fixed; border:1px solid var(--borde); }}
  .horario th, .horario td {{ border:1px solid var(--borde); vertical-align:top; padding:.3rem; }}
  .horario thead th {{ background:var(--azul); color:#fff; text-transform:uppercase; letter-spacing:.06em; font-size:.85rem; padding:.5rem .3rem; }}
  .horario tbody th {{ background:var(--suave); text-align:left; width:6.5rem; color:var(--azul); }}
  .hora {{ display:block; font-size:.95rem; }}
  .hora__fin {{ display:block; font-size:.75rem; color:var(--tenue); }}
  .clase {{ border-left:4px solid var(--verde); background:#fbfcf7; border-radius:6px; padding:.3rem .4rem; margin-bottom:.25rem; }}
  .clase p {{ margin:0; }}
  .clase__titulo {{ font-weight:700; color:var(--azul); font-size:.88rem; line-height:1.2; }}
  .clase__meta {{ font-size:.74rem; color:var(--tenue); }}
  .vacio {{ color:#aab2c6; text-align:center; margin:0; }}
  .detalle {{ font-size:.9rem; border:1px solid var(--borde); }}
  .detalle th {{ background:var(--suave); color:var(--azul); text-align:left; font-size:.72rem; text-transform:uppercase; letter-spacing:.05em; padding:.45rem; border-bottom:2px solid var(--azul); }}
  .detalle td {{ padding:.45rem; border-bottom:1px solid var(--borde); }}
  .pie {{ margin-top:2rem; padding-top:.8rem; border-top:2px solid var(--verde); color:var(--tenue); font-size:.8rem; }}
  @media print {{
    body {{ background:#fff; font-size:11pt; }}
    main {{ padding:0; max-width:none; }}
    h2 {{ page-break-after:avoid; }}
    thead {{ display:table-header-group; }}
    tr {{ page-break-inside:avoid; }}
    @page {{ size: A4 landscape; margin: 1cm; }}
  }}
</style>
</head>
<body>
<header class="cabecera">
  <p class="uni">{universidad}</p>
  <h1>Horario docente</h1>
  <p class="sub">{facultad} · Maestría MAIPA</p>
</header>
<main>
  <h2>{titulo}</h2>
  <p class="meta">Curso {curso} · Semestre {semestre} · Versión: {version} · {semanas} semanas · Generado el {generado}</p>
  <div class="datos">
    <div class="dato"><strong>{cantidad}</strong><span>clases semanales</span></div>
    <div class="dato"><strong>{horas} h</strong><span>horas frente a grupo</span></div>
    <div class="dato"><strong>{docentes}</strong><span>docentes</span></div>
    <div class="dato"><strong>{semanas}</strong><span>semanas del período</span></div>
  </div>
  <h2>Vista semanal</h2>
  <table class="horario">
    <thead><tr><th scope="col">Franja</th>{cabeceras}</tr></thead>
    <tbody>
      {filas}
    </tbody>
  </table>
  <h2>Detalle de clases</h2>
  <table class="detalle">
    <thead><tr><th>Día</th><th>Horario</th><th>Asignatura</th><th>Tipo</th><th>Grupo</th><th>Docente</th><th>Local</th></tr></thead>
    <tbody>
      {detalle}
    </tbody>
  </table>
  <p class="pie">Generado con el Generador de horarios docentes de la Universidad de Holguín (Maestría MAIPA).</p>
</main>
</body>
</html>"#,
        universidad = escapar(&horario.universidad),
        facultad = escapar(&horario.facultad),
        titulo = escapar(&titulo),
        curso = escapar(&horario.curso),
        semestre = escapar(&horario.semestre),
        version = escapar(horario.activa().map(|v| v.nombre.as_str()).unwrap_or("sin versión")),
        semanas = semanas,
        generado = generado,
        cantidad = lecciones.len(),
        horas = horas,
        docentes = docentes,
        cabeceras = DIAS.iter().map(|dia| format!("<th scope=\"col\">{dia}</th>")).collect::<String>(),
        filas = filas,
        detalle = detalle,
    )
}

/* ------------------------------------------------------------------ */
/* iCalendar                                                          */
/* ------------------------------------------------------------------ */

fn escapar_ics(texto: &str) -> String {
    let mut salida = String::with_capacity(texto.len());
    for caracter in texto.chars() {
        match caracter {
            '\\' => salida.push_str("\\\\"),
            ';' => salida.push_str("\\;"),
            ',' => salida.push_str("\\,"),
            '\n' => salida.push_str("\\n"),
            '\r' => {}
            otro => salida.push(otro),
        }
    }
    salida
}

/// Pliega una línea a 75 octetos como pide RFC 5545, sin partir caracteres.
fn plegar(linea: &str) -> String {
    if linea.len() <= 75 {
        return linea.to_string();
    }
    let mut salida = String::new();
    let mut actual = String::new();
    let mut tamano = 0usize;
    for caracter in linea.chars() {
        let bytes = caracter.len_utf8();
        if tamano + bytes > 74 {
            salida.push_str(&actual);
            salida.push_str("\r\n");
            actual.clear();
            actual.push(' ');
            tamano = 1;
        }
        actual.push(caracter);
        tamano += bytes;
    }
    salida.push_str(&actual);
    salida
}

fn sello_utc() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let segundos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dias = i64::try_from(segundos / 86_400).unwrap_or(0);
    let resto = segundos % 86_400;
    let fecha: String = crate::modelo::fecha_iso(dias).chars().filter(char::is_ascii_digit).collect();
    format!("{fecha}T{:02}{:02}{:02}Z", resto / 3600, (resto % 3600) / 60, resto % 60)
}

fn sello_local(fecha: &str, hora: &str) -> String {
    let mut partes = hora.split(':');
    let horas = partes.next().unwrap_or("00");
    let minutos = partes.next().unwrap_or("00");
    let limpia: String = fecha.chars().filter(char::is_ascii_digit).collect();
    format!("{limpia}T{horas:0>2}{minutos:0>2}00")
}

fn primera_clase(horario: &Horario, leccion: &Leccion) -> String {
    let lunes = lunes_de(&horario.inicio);
    match dias_desde_1970(&lunes) {
        Some(base) => crate::modelo::fecha_iso(base + i64::from(leccion.dia)),
        None => lunes,
    }
}

/// Calendario iCalendar con una serie semanal por clase hasta el fin del semestre.
pub fn ics(horario: &Horario, filtro: &Filtro) -> String {
    let lecciones = horario.filtrar(filtro);
    let titulo = horario.titulo(filtro);
    let semanas = horario.semanas();
    let version = horario.activa().map(|v| v.id.clone()).unwrap_or_default();

    let mut lineas = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//Universidad de Holguin//Generador de Horarios (MAIPA)//ES".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        format!("X-WR-CALNAME:{}", escapar_ics(&format!("Horario UHO — {titulo}"))),
        "X-WR-TIMEZONE:America/Havana".to_string(),
    ];

    let ahora = sello_utc();
    for leccion in &lecciones {
        let Some(turno) = horario.turno(&leccion.turno) else {
            continue;
        };
        let etiqueta = horario.etiqueta(leccion);
        let primera = primera_clase(horario, leccion);
        let ultima = sumar_dias(&primera, i64::from(semanas.saturating_sub(1)) * 7);
        let descripcion = [
            format!("Docente: {}", etiqueta.profesor),
            format!("Grupo: {}{}", etiqueta.grupo, if etiqueta.carrera.is_empty() { String::new() } else { format!(" — {}", etiqueta.carrera) }),
            format!("Tipo: {}", etiqueta.tipo),
            format!("Curso: {} · Semestre {}", horario.curso, horario.semestre),
            format!("{} — {}", horario.facultad, horario.universidad),
        ]
        .join("\n");

        lineas.push("BEGIN:VEVENT".to_string());
        lineas.push(format!("UID:{}-{}@horario.uho.edu.cu", escapar_ics(&leccion.id), escapar_ics(&version)));
        lineas.push(format!("DTSTAMP:{ahora}"));
        lineas.push(format!("DTSTART:{}", sello_local(&primera, &turno.inicio)));
        lineas.push(format!("DTEND:{}", sello_local(&primera, &turno.fin)));
        lineas.push(format!("RRULE:FREQ=WEEKLY;UNTIL={}", sello_local(&ultima, &turno.fin)));
        lineas.push(format!("SUMMARY:{}", escapar_ics(&format!("{} ({})", etiqueta.asignatura, etiqueta.grupo))));
        lineas.push(format!("DESCRIPTION:{}", escapar_ics(&descripcion)));
        lineas.push(format!("LOCATION:{}", escapar_ics(if etiqueta.local == "Sin local" { "" } else { &etiqueta.local })));
        lineas.push(format!("CATEGORIES:{}", escapar_ics(&etiqueta.tipo)));
        lineas.push("STATUS:CONFIRMED".to_string());
        lineas.push("TRANSP:OPAQUE".to_string());
        lineas.push("END:VEVENT".to_string());
    }

    lineas.push("END:VCALENDAR".to_string());
    let mut salida = lineas.iter().map(|linea| plegar(linea)).collect::<Vec<_>>().join("\r\n");
    salida.push_str("\r\n");
    salida
}

/* ------------------------------------------------------------------ */
/* Correo del centro                                                  */
/* ------------------------------------------------------------------ */

/// El mensaje con el que la secretaría docente envía el horario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correo {
    pub destinatario: String,
    pub asunto: String,
    pub cuerpo: String,
}

pub fn correo(horario: &Horario, filtro: &Filtro) -> Correo {
    let lecciones = horario.filtrar(filtro);
    let docente = match filtro {
        Filtro::Profesor(id) => horario.profesor(id),
        _ => None,
    };
    let destinatario = docente.map(|p| p.correo.clone()).unwrap_or_default();
    let asunto = match docente {
        Some(profesor) => format!("Horario docente {} · {}", horario.curso, profesor.nombre),
        None => format!("Horario docente {} · {}", horario.curso, horario.titulo(filtro)),
    };

    let mut cuerpo = String::new();
    cuerpo.push_str(&match docente {
        Some(profesor) => format!("Estimado/a {}:\n\n", profesor.nombre),
        None => "Estimado/a colega:\n\n".to_string(),
    });
    cuerpo.push_str(&format!(
        "Le enviamos el horario docente correspondiente al curso {}, semestre {}, de la {} de la {}.\n\n",
        horario.curso, horario.semestre, horario.facultad, horario.universidad
    ));
    if lecciones.is_empty() {
        cuerpo.push_str("No hay clases programadas para esta selección.\n\n");
    } else {
        for leccion in &lecciones {
            let e = horario.etiqueta(leccion);
            cuerpo.push_str(&format!(
                "{} {}–{}  {} ({}){}\n",
                e.dia,
                e.inicio,
                e.fin,
                e.asignatura,
                e.grupo,
                if e.local == "Sin local" { String::new() } else { format!(" · {}", e.local) }
            ));
        }
        cuerpo.push_str(&format!(
            "\nTotal: {} clase(s) semanales, {} horas frente a grupo, {} semanas del período.\n\n",
            lecciones.len(),
            horas_de(horario, &lecciones),
            horario.semanas()
        ));
    }
    cuerpo.push_str("Adjuntamos el calendario en formato .ics, que puede importar en el calendario de su teléfono o de su correo.\n\n");
    cuerpo.push_str("Saludos cordiales,\nSecretaría Docente\n");
    cuerpo.push_str(&format!("{} — {}", horario.facultad, horario.universidad));

    Correo { destinatario, asunto, cuerpo }
}

/// Enlace `mailto:` para abrir el cliente de correo con el mensaje ya escrito.
pub fn enlace_mailto(correo: &Correo) -> String {
    let mut salida = String::from("mailto:");
    salida.push_str(&codificar(&correo.destinatario));
    salida.push_str("?subject=");
    salida.push_str(&codificar(&correo.asunto));
    salida.push_str("&body=");
    salida.push_str(&codificar(&correo.cuerpo));
    salida
}

fn codificar(texto: &str) -> String {
    let mut salida = String::new();
    for byte in texto.bytes() {
        let seguro = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'@');
        if seguro {
            salida.push(char::from(byte));
        } else {
            salida.push_str(&format!("%{byte:02X}"));
        }
    }
    salida
}

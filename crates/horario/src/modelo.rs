// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Modelo del horario docente: docentes, grupos, asignaturas-grupo, locales, franjas, lecciones y
//! versiones del horario.
//!
//! Los identificadores son texto (`p4`, `g1`, `a2`, `e-7`) para que el archivo JSON se lea y se
//! corrija a mano si hace falta. Nada de este módulo toca la red: el horario vive en un archivo
//! que el programa lee y escribe.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Versión del formato del archivo del horario.
pub const ESQUEMA: u32 = 1;

pub const DIAS: [&str; 5] = ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes"];
pub const CATEGORIAS: [&str; 5] = ["Instructor", "Asistente", "Auxiliar", "Titular", "Profesor Consultante"];
pub const DEPARTAMENTOS: [&str; 3] = ["Informática", "Matemática", "Ciencia de la Información"];
pub const TIPOS_ACTIVIDAD: [&str; 5] = ["Conferencia", "Clase práctica", "Laboratorio", "Seminario", "Taller"];
pub const TIPOS_LOCAL: [&str; 4] = ["Aula", "Laboratorio", "Aula especializada", "Auditorio"];
pub const CARRERAS: [&str; 5] = [
    "Ingeniería Informática",
    "Licenciatura en Matemática",
    "Licenciatura en Ciencia de la Información",
    "Educación Matemática",
    "Educación Informática",
];

static CONTADOR: AtomicU64 = AtomicU64::new(0);

/// Identificador corto y único para lo que se crea mientras el programa corre.
pub fn nuevo_id(prefijo: &str) -> String {
    let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{prefijo}-{nanos:x}{n:x}")
}

/// Una franja horaria de la facultad (un turno de clases).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turno {
    pub id: String,
    pub inicio: String,
    pub fin: String,
    /// Horas que cuenta un encuentro en esta franja.
    pub horas: u32,
}

impl Turno {
    pub fn nuevo(id: &str, inicio: &str, fin: &str, horas: u32) -> Self {
        Turno { id: id.to_string(), inicio: inicio.to_string(), fin: fin.to_string(), horas }
    }
}

/// Un docente del claustro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profesor {
    pub id: String,
    pub nombre: String,
    pub categoria: String,
    pub departamento: String,
    pub correo: String,
    /// Umbral propio de sobrecarga (horas frente a grupo por semana); `None` usa el general.
    pub umbral: Option<u32>,
    /// Franjas en que declaró que no puede impartir clases, como `3|t2` (día y turno).
    pub bloqueos: Vec<String>,
}

impl Profesor {
    pub fn umbral_efectivo(&self, general: u32) -> u32 {
        match self.umbral {
            Some(horas) if horas > 0 => horas,
            _ => general,
        }
    }
}

/// Un grupo docente (un año de una carrera).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grupo {
    pub id: String,
    pub nombre: String,
    pub carrera: String,
    pub ano: u8,
    pub matricula: u32,
}

/// Una asignatura-grupo: lo que se planifica y se ubica en el horario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asignatura {
    pub id: String,
    pub nombre: String,
    pub codigo: String,
    pub grupo: String,
    /// Docente responsable; `None` es cobertura pendiente.
    pub profesor: Option<String>,
    /// Encuentros por semana que exige el plan.
    pub encuentros: u32,
    /// Horas totales del plan de estudio.
    pub horas: u32,
    pub tipo: String,
    pub local_preferido: Option<String>,
    pub observaciones: String,
}

/// Un local donde se imparte docencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    pub id: String,
    pub nombre: String,
    pub tipo: String,
    pub capacidad: u32,
}

/// Una lección: un encuentro de una asignatura-grupo en una franja concreta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leccion {
    pub id: String,
    pub asignatura: String,
    /// Índice en [`DIAS`] (0 = lunes).
    pub dia: u8,
    pub turno: String,
    pub local: Option<String>,
    pub nota: String,
}

/// Una versión guardada del horario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub nombre: String,
    pub nota: String,
    pub creada: String,
    pub modificada: String,
    pub lecciones: Vec<Leccion>,
}

/// Todo el estado del generador.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Horario {
    pub esquema: u32,
    pub universidad: String,
    pub facultad: String,
    pub curso: String,
    pub semestre: String,
    /// Primer día del semestre, `AAAA-MM-DD` (el lunes de la semana 1).
    pub inicio: String,
    pub fin: String,
    pub umbral_semanal: u32,
    pub jornada_semanal: u32,
    pub turnos: Vec<Turno>,
    pub profesores: Vec<Profesor>,
    pub grupos: Vec<Grupo>,
    pub asignaturas: Vec<Asignatura>,
    pub locales: Vec<Local>,
    pub versiones: Vec<Version>,
    pub activa: String,
}

/// Qué parte del horario se mira o se publica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filtro {
    Todo,
    Profesor(String),
    Grupo(String),
    Ano(u8),
    Asignatura(String),
    Carrera(String),
}

/// Lo que se ve de una lección: su asignatura, su grupo, su docente y su local, ya resueltos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Etiqueta {
    pub asignatura: String,
    pub codigo: String,
    pub tipo: String,
    pub grupo: String,
    pub carrera: String,
    pub ano: u8,
    pub matricula: u32,
    pub profesor: String,
    pub correo: String,
    pub local: String,
    pub dia: String,
    pub dia_indice: u8,
    pub inicio: String,
    pub fin: String,
    pub horas: u32,
    pub nota: String,
}

/// Diferencias entre dos versiones, comparando las lecciones por su identificador.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diferencia {
    pub agregadas: Vec<Leccion>,
    pub quitadas: Vec<Leccion>,
    /// (antes, después, qué cambió: «día», «franja», «local» o «asignatura»).
    pub cambiadas: Vec<(Leccion, Leccion, Vec<String>)>,
}

/// Un día del calendario como número de días desde 1970-01-01 (para medir semanas).
pub fn dias_desde_1970(iso: &str) -> Option<i64> {
    let mut partes = iso.trim().split('-');
    let ano: i64 = partes.next()?.parse().ok()?;
    let mes: i64 = partes.next()?.parse().ok()?;
    let dia: i64 = partes.next()?.parse().ok()?;
    if !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    let y = if mes <= 2 { ano - 1 } else { ano };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (mes + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dia - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// `07/09/2026` a partir de `2026-09-07`.
pub fn fecha_corta(iso: &str) -> String {
    let partes: Vec<&str> = iso.trim().split('-').collect();
    match partes.as_slice() {
        [ano, mes, dia] => format!("{dia}/{mes}/{ano}"),
        _ => iso.to_string(),
    }
}

/// Qué se encontró al abrir el archivo del horario.
#[derive(Debug, Clone, PartialEq)]
pub enum Apertura {
    /// No había archivo: el horario empieza con el ejemplo.
    Nueva,
    /// El archivo se leyó sin problemas.
    Cargado(Box<Horario>),
    /// Había archivo pero no se pudo leer. Se deja intacto para no perder nada.
    Danado(String),
}

/// Abre el horario de `ruta` sin escribir nada: separa el archivo que falta del que está dañado,
/// que es lo que permite no pisar un horario real con los datos de ejemplo.
pub fn abrir(ruta: &Path) -> Apertura {
    if !ruta.exists() {
        return Apertura::Nueva;
    }
    match Horario::cargar(ruta) {
        Ok(horario) => Apertura::Cargado(Box::new(horario)),
        Err(e) => Apertura::Danado(e.to_string()),
    }
}

/// La copia del guardado anterior: `horario-uho.json.bak`.
pub fn ruta_respaldo(ruta: &Path) -> PathBuf {
    con_sufijo(ruta, ".bak")
}

fn con_sufijo(ruta: &Path, sufijo: &str) -> PathBuf {
    let mut nombre = ruta.as_os_str().to_os_string();
    nombre.push(sufijo);
    PathBuf::from(nombre)
}

/// `08:40` a los minutos desde la medianoche (520), que es como se mide si dos franjas se pisan.
pub fn minutos_de(hora: &str) -> Option<u32> {
    let (horas, minutos) = hora.trim().split_once(':')?;
    let horas: u32 = horas.trim().parse().ok()?;
    let minutos: u32 = minutos.trim().parse().ok()?;
    (horas < 24 && minutos < 60).then_some(horas * 60 + minutos)
}

pub fn turnos_por_defecto() -> Vec<Turno> {
    vec![
        Turno::nuevo("t1", "08:00", "09:40", 2),
        Turno::nuevo("t2", "09:50", "11:30", 2),
        Turno::nuevo("t3", "11:40", "13:20", 2),
        Turno::nuevo("t4", "13:30", "15:10", 2),
        Turno::nuevo("t5", "15:20", "17:00", 2),
    ]
}

pub fn hoy_iso() -> String {
    ahora()
}

fn ahora() -> String {
    // Fecha local aproximada en ISO a partir de los segundos del reloj: no hace falta más para
    // ordenar versiones y decir «cuándo se guardó».
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => {
            let segundos = d.as_secs() as i64;
            let dias = segundos / 86_400;
            let resto = segundos % 86_400;
            let (ano, mes, dia) = civil_de(dias);
            format!("{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}", resto / 3600, (resto % 3600) / 60, resto % 60)
        }
        Err(_) => "1970-01-01T00:00:00".to_string(),
    }
}

/// `AAAA-MM-DD` del día número `dias` (desde 1970-01-01).
pub fn fecha_iso(dias: i64) -> String {
    let (ano, mes, dia) = civil_de(dias);
    format!("{ano:04}-{mes:02}-{dia:02}")
}

/// El lunes de la semana de `iso` (el horario empieza siempre en lunes).
pub fn lunes_de(iso: &str) -> String {
    match dias_desde_1970(iso) {
        // 1970-01-01 fue jueves: (días + 3) % 7 da el día de la semana con 0 = lunes.
        Some(dias) => fecha_iso(dias - (dias + 3).rem_euclid(7)),
        None => iso.to_string(),
    }
}

/// Suma días a una fecha `AAAA-MM-DD`.
pub fn sumar_dias(iso: &str, dias: i64) -> String {
    match dias_desde_1970(iso) {
        Some(base) => fecha_iso(base + dias),
        None => iso.to_string(),
    }
}

/// `dias_desde_1970` al revés (algoritmo civil_from_days).
fn civil_de(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    (if mes <= 2 { y + 1 } else { y }, mes, dia)
}

impl Filtro {
    /// `todo`, `profesor:p2`, `grupo:g1`, `ano:3`, `asignatura:a2`, `carrera:Ingeniería Informática`.
    pub fn desde_texto(texto: &str) -> Self {
        let texto = texto.trim();
        if let Some((tipo, valor)) = texto.split_once(':') {
            let valor = valor.trim().to_string();
            match tipo.trim().to_lowercase().as_str() {
                "profesor" => return Filtro::Profesor(valor),
                "grupo" => return Filtro::Grupo(valor),
                "ano" | "año" => {
                    if let Ok(ano) = valor.parse() {
                        return Filtro::Ano(ano);
                    }
                }
                "asignatura" => return Filtro::Asignatura(valor),
                "carrera" => return Filtro::Carrera(valor),
                _ => {}
            }
        }
        Filtro::Todo
    }

    pub fn etiqueta(&self) -> &'static str {
        match self {
            Filtro::Todo => "Todo el horario",
            Filtro::Profesor(_) => "Docente",
            Filtro::Grupo(_) => "Grupo",
            Filtro::Ano(_) => "Año",
            Filtro::Asignatura(_) => "Asignatura",
            Filtro::Carrera(_) => "Carrera",
        }
    }
}

impl Horario {
    pub fn activa(&self) -> Option<&Version> {
        self.versiones.iter().find(|v| v.id == self.activa).or_else(|| self.versiones.first())
    }

    pub fn activa_mut(&mut self) -> Option<&mut Version> {
        let id = self.activa.clone();
        let indice = self.versiones.iter().position(|v| v.id == id).or(if self.versiones.is_empty() { None } else { Some(0) })?;
        self.versiones.get_mut(indice)
    }

    pub fn lecciones(&self) -> &[Leccion] {
        self.activa().map(|v| v.lecciones.as_slice()).unwrap_or(&[])
    }

    pub fn tocar(&mut self) {
        let momento = ahora();
        if let Some(version) = self.activa_mut() {
            version.modificada = momento;
        }
    }

    pub fn profesor(&self, id: &str) -> Option<&Profesor> {
        self.profesores.iter().find(|p| p.id == id)
    }

    pub fn grupo(&self, id: &str) -> Option<&Grupo> {
        self.grupos.iter().find(|g| g.id == id)
    }

    pub fn asignatura(&self, id: &str) -> Option<&Asignatura> {
        self.asignaturas.iter().find(|a| a.id == id)
    }

    pub fn local(&self, id: &str) -> Option<&Local> {
        self.locales.iter().find(|l| l.id == id)
    }

    pub fn turno(&self, id: &str) -> Option<&Turno> {
        self.turnos.iter().find(|t| t.id == id)
    }

    /// Semanas que abarca el período configurado.
    pub fn semanas(&self) -> u32 {
        match (dias_desde_1970(&self.inicio), dias_desde_1970(&self.fin)) {
            (Some(a), Some(b)) if b > a => u32::try_from((b - a) / 7 + 1).unwrap_or(1),
            _ => 1,
        }
    }

    pub fn carga_por_turno(&self, turno: &str) -> u32 {
        self.turno(turno).map(|t| t.horas).unwrap_or(0)
    }

    /// Todo lo que hace falta para mostrar o publicar una lección.
    pub fn etiqueta(&self, leccion: &Leccion) -> Etiqueta {
        let asignatura = self.asignatura(&leccion.asignatura);
        let grupo = asignatura.and_then(|a| self.grupo(&a.grupo));
        let docente = asignatura.and_then(|a| a.profesor.as_deref()).and_then(|id| self.profesor(id));
        let local = leccion.local.as_deref().and_then(|id| self.local(id));
        let turno = self.turno(&leccion.turno);
        Etiqueta {
            asignatura: asignatura.map(|a| a.nombre.clone()).unwrap_or_else(|| "Asignatura eliminada".into()),
            codigo: asignatura.map(|a| a.codigo.clone()).unwrap_or_default(),
            tipo: asignatura.map(|a| a.tipo.clone()).unwrap_or_default(),
            grupo: grupo.map(|g| g.nombre.clone()).unwrap_or_else(|| "Sin grupo".into()),
            carrera: grupo.map(|g| g.carrera.clone()).unwrap_or_default(),
            ano: grupo.map(|g| g.ano).unwrap_or(0),
            matricula: grupo.map(|g| g.matricula).unwrap_or(0),
            profesor: docente.map(|p| p.nombre.clone()).unwrap_or_else(|| "Sin docente".into()),
            correo: docente.map(|p| p.correo.clone()).unwrap_or_default(),
            local: local.map(|l| l.nombre.clone()).unwrap_or_else(|| "Sin local".into()),
            dia: DIAS.get(leccion.dia as usize).copied().unwrap_or("Día desconocido").to_string(),
            dia_indice: leccion.dia,
            inicio: turno.map(|t| t.inicio.clone()).unwrap_or_default(),
            fin: turno.map(|t| t.fin.clone()).unwrap_or_default(),
            horas: turno.map(|t| t.horas).unwrap_or(0),
            nota: leccion.nota.clone(),
        }
    }

    /// Las lecciones de la versión activa que cumplen el filtro, en orden de semana.
    pub fn filtrar(&self, filtro: &Filtro) -> Vec<Leccion> {
        let mut seleccion: Vec<Leccion> = self
            .lecciones()
            .iter()
            .filter(|leccion| {
                let asignatura = self.asignatura(&leccion.asignatura);
                let grupo = asignatura.and_then(|a| self.grupo(&a.grupo));
                match filtro {
                    Filtro::Todo => true,
                    Filtro::Profesor(id) => asignatura.and_then(|a| a.profesor.as_deref()) == Some(id.as_str()),
                    Filtro::Grupo(id) => asignatura.map(|a| a.grupo.as_str()) == Some(id.as_str()),
                    Filtro::Ano(ano) => grupo.map(|g| g.ano) == Some(*ano),
                    Filtro::Asignatura(id) => leccion.asignatura == *id,
                    Filtro::Carrera(carrera) => grupo.map(|g| g.carrera == *carrera).unwrap_or(false),
                }
            })
            .cloned()
            .collect();
        let posicion = |turno: &str| self.turnos.iter().position(|t| t.id == turno).unwrap_or(usize::MAX);
        seleccion.sort_by(|a, b| a.dia.cmp(&b.dia).then_with(|| posicion(&a.turno).cmp(&posicion(&b.turno))));
        seleccion
    }

    /// Nombre del conjunto filtrado, para los títulos de pantalla y de los informes.
    pub fn titulo(&self, filtro: &Filtro) -> String {
        match filtro {
            Filtro::Todo => "Todo el horario".to_string(),
            Filtro::Profesor(id) => self.profesor(id).map(|p| format!("Docente: {}", p.nombre)).unwrap_or_else(|| "Docente desconocido".into()),
            Filtro::Grupo(id) => self.grupo(id).map(|g| format!("Grupo: {}", g.nombre)).unwrap_or_else(|| "Grupo desconocido".into()),
            Filtro::Ano(ano) => format!("{ano}º año"),
            Filtro::Asignatura(id) => {
                self.asignatura(id).map(|a| format!("Asignatura: {}", a.nombre)).unwrap_or_else(|| "Asignatura desconocida".into())
            }
            Filtro::Carrera(carrera) => format!("Carrera: {carrera}"),
        }
    }

    /* -------------------------------------------------------------- */
    /* Versiones                                                       */
    /* -------------------------------------------------------------- */

    pub fn crear_version(&mut self, nombre: &str, nota: &str) -> String {
        let momento = ahora();
        let lecciones = self.lecciones().to_vec();
        let id = nuevo_id("v");
        let nombre = nombre.trim();
        let version = Version {
            id: id.clone(),
            nombre: if nombre.is_empty() { format!("Horario del {}", fecha_corta(&momento)) } else { nombre.to_string() },
            nota: nota.trim().to_string(),
            creada: momento.clone(),
            modificada: momento,
            lecciones,
        };
        self.versiones.insert(0, version);
        self.activa = id.clone();
        id
    }

    pub fn duplicar_version(&mut self, id: &str) -> Option<String> {
        let original = self.versiones.iter().find(|v| v.id == id)?.clone();
        let momento = ahora();
        let nuevo = nuevo_id("v");
        self.versiones.insert(
            0,
            Version {
                id: nuevo.clone(),
                nombre: format!("Copia de {}", original.nombre),
                nota: original.nota,
                creada: momento.clone(),
                modificada: momento,
                lecciones: original.lecciones,
            },
        );
        self.activa = nuevo.clone();
        Some(nuevo)
    }

    pub fn restaurar_version(&mut self, id: &str) -> Option<String> {
        let original = self.versiones.iter().find(|v| v.id == id)?.clone();
        let momento = ahora();
        let nuevo = nuevo_id("v");
        self.versiones.insert(
            0,
            Version {
                id: nuevo.clone(),
                nombre: format!("Restauración de «{}»", original.nombre),
                nota: format!("Horario recuperado de la versión guardada el {}.", fecha_corta(&original.creada)),
                creada: momento.clone(),
                modificada: momento,
                lecciones: original.lecciones,
            },
        );
        self.activa = nuevo.clone();
        Some(nuevo)
    }

    pub fn renombrar_version(&mut self, id: &str, nombre: &str, nota: &str) -> bool {
        let momento = ahora();
        let Some(version) = self.versiones.iter_mut().find(|v| v.id == id) else {
            return false;
        };
        if !nombre.trim().is_empty() {
            version.nombre = nombre.trim().to_string();
        }
        version.nota = nota.trim().to_string();
        version.modificada = momento;
        true
    }

    pub fn eliminar_version(&mut self, id: &str) -> Result<(), String> {
        if self.versiones.len() <= 1 {
            return Err("Debe quedar al menos una versión del horario.".into());
        }
        let Some(indice) = self.versiones.iter().position(|v| v.id == id) else {
            return Err("La versión ya no existe.".into());
        };
        self.versiones.remove(indice);
        if self.activa == id {
            self.activa = self.versiones.first().map(|v| v.id.clone()).unwrap_or_default();
        }
        Ok(())
    }

    pub fn comparar(&self, a: &str, b: &str) -> Option<Diferencia> {
        let antes = self.versiones.iter().find(|v| v.id == a)?;
        let despues = self.versiones.iter().find(|v| v.id == b)?;
        let mut diferencia = Diferencia::default();
        for leccion in &despues.lecciones {
            if !antes.lecciones.iter().any(|l| l.id == leccion.id) {
                diferencia.agregadas.push(leccion.clone());
            }
        }
        for leccion in &antes.lecciones {
            match despues.lecciones.iter().find(|l| l.id == leccion.id) {
                None => diferencia.quitadas.push(leccion.clone()),
                Some(otra) => {
                    let mut cambios = Vec::new();
                    if leccion.asignatura != otra.asignatura {
                        cambios.push("asignatura".to_string());
                    }
                    if leccion.dia != otra.dia {
                        cambios.push("día".to_string());
                    }
                    if leccion.turno != otra.turno {
                        cambios.push("franja".to_string());
                    }
                    if leccion.local != otra.local {
                        cambios.push("local".to_string());
                    }
                    if !cambios.is_empty() {
                        diferencia.cambiadas.push((leccion.clone(), otra.clone(), cambios));
                    }
                }
            }
        }
        Some(diferencia)
    }

    /* -------------------------------------------------------------- */
    /* Persistencia                                                    */
    /* -------------------------------------------------------------- */

    pub fn cargar(ruta: &Path) -> io::Result<Self> {
        let texto = std::fs::read_to_string(ruta)?;
        let mut horario: Horario =
            serde_json::from_str(&texto).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", ruta.display())))?;
        horario.normalizar();
        Ok(horario)
    }

    pub fn guardar(&self, ruta: &Path) -> io::Result<()> {
        let texto = serde_json::to_string_pretty(self).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        std::fs::write(ruta, texto)
    }

    /// Escribe el horario sin dejarlo a medias: primero un archivo temporal y solo después el
    /// definitivo. El archivo que había queda como copia de seguridad (`.bak`) antes de sustituirlo,
    /// así un guardado roto nunca borra el horario del semestre.
    pub fn guardar_seguro(&self, ruta: &Path) -> io::Result<()> {
        let texto = serde_json::to_string_pretty(self).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        let temporal = con_sufijo(ruta, ".tmp");
        std::fs::write(&temporal, texto)?;
        if ruta.exists()
            && let Err(e) = std::fs::copy(ruta, ruta_respaldo(ruta))
        {
            let _ = std::fs::remove_file(&temporal);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&temporal, ruta) {
            let _ = std::fs::remove_file(&temporal);
            return Err(e);
        }
        Ok(())
    }

    /// El horario de la copia de seguridad, si la hay.
    pub fn cargar_respaldo(ruta: &Path) -> io::Result<Self> {
        Self::cargar(&ruta_respaldo(ruta))
    }

    /// Aparta un archivo que no se pudo leer con el sufijo `.danado`, para poder empezar de cero
    /// sin perder lo que había.
    pub fn apartar(ruta: &Path) -> io::Result<PathBuf> {
        let destino = con_sufijo(ruta, ".danado");
        std::fs::rename(ruta, &destino)?;
        Ok(destino)
    }

    pub fn respaldo_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Deja el estado en algo que se pueda usar: al menos una versión, la activa existente y unos
    /// umbrales razonables.
    pub fn normalizar(&mut self) {
        if self.turnos.is_empty() {
            self.turnos = turnos_por_defecto();
        }
        if self.umbral_semanal == 0 {
            self.umbral_semanal = 20;
        }
        if self.jornada_semanal == 0 {
            self.jornada_semanal = 44;
        }
        let momento = ahora();
        if self.versiones.is_empty() {
            self.versiones.push(Version {
                id: "v1".to_string(),
                nombre: "Horario en blanco".to_string(),
                nota: String::new(),
                creada: momento.clone(),
                modificada: momento,
                lecciones: Vec::new(),
            });
        }
        if !self.versiones.iter().any(|v| v.id == self.activa) {
            self.activa = self.versiones.first().map(|v| v.id.clone()).unwrap_or_default();
        }
    }

    /* -------------------------------------------------------------- */
    /* Datos de ejemplo                                                */
    /* -------------------------------------------------------------- */

    /// Un horario de demostración de la facultad. Los docentes y las asignaturas son inventados;
    /// incluye un conflicto deliberado (dos clases del mismo docente en la misma franja) para que
    /// la detección se pueda mostrar.
    pub fn demo() -> Self {
        let turnos = turnos_por_defecto();

        let profesor = |id: &str, nombre: &str, categoria: &str, departamento: &str, correo: &str, bloqueos: Vec<&str>| Profesor {
            id: id.to_string(),
            nombre: nombre.to_string(),
            categoria: categoria.to_string(),
            departamento: departamento.to_string(),
            correo: correo.to_string(),
            umbral: None,
            bloqueos: bloqueos.into_iter().map(str::to_string).collect(),
        };
        let profesores = vec![
            profesor("p1", "Dr.C. Orlando Batista Reyes", "Titular", "Informática", "o.batista@uho.edu.cu", vec![]),
            profesor("p2", "MsC. Dayana Aguilera Pérez", "Auxiliar", "Informática", "d.aguilera@uho.edu.cu", vec![]),
            profesor("p3", "MsC. Yunier Rodríguez Santiesteban", "Asistente", "Informática", "y.rodriguez@uho.edu.cu", vec![]),
            profesor("p4", "Lic. Mariela Céspedes Torres", "Instructor", "Informática", "m.cespedes@uho.edu.cu", vec!["4|t4", "4|t5"]),
            profesor("p5", "Dr.C. Lissette Fonseca Núñez", "Titular", "Matemática", "l.fonseca@uho.edu.cu", vec![]),
            profesor("p6", "MsC. Ernesto Pupo Verdecia", "Auxiliar", "Matemática", "e.pupo@uho.edu.cu", vec![]),
            profesor("p7", "Lic. Ana Caridad Peña Leyva", "Asistente", "Matemática", "a.pena@uho.edu.cu", vec![]),
            profesor("p8", "MsC. Rolando Ochoa Mayo", "Auxiliar", "Ciencia de la Información", "r.ochoa@uho.edu.cu", vec!["0|t5"]),
            profesor("p9", "Lic. Yamilé Sarmiento Cruz", "Instructor", "Matemática", "y.sarmiento@uho.edu.cu", vec![]),
            profesor("p10", "Ing. Frank la Rosa Betancourt", "Instructor", "Informática", "f.larosa@uho.edu.cu", vec![]),
        ];

        let grupo = |id: &str, nombre: &str, carrera: &str, ano: u8, matricula: u32| Grupo {
            id: id.to_string(),
            nombre: nombre.to_string(),
            carrera: carrera.to_string(),
            ano,
            matricula,
        };
        let grupos = vec![
            grupo("g1", "1ro Informática", CARRERAS[0], 1, 28),
            grupo("g2", "2do Informática", CARRERAS[0], 2, 26),
            grupo("g3", "3ro Informática", CARRERAS[0], 3, 24),
            grupo("g4", "1ro Matemática", CARRERAS[1], 1, 18),
            grupo("g5", "2do Matemática", CARRERAS[1], 2, 16),
            grupo("g6", "4to Ciencia de la Información", CARRERAS[2], 4, 20),
        ];

        let local = |id: &str, nombre: &str, tipo: &str, capacidad: u32| Local {
            id: id.to_string(),
            nombre: nombre.to_string(),
            tipo: tipo.to_string(),
            capacidad,
        };
        let locales = vec![
            local("l1", "Aula 12", "Aula", 40),
            local("l2", "Aula 21", "Aula", 35),
            local("l3", "Laboratorio de Computación 1", "Laboratorio", 25),
            local("l4", "Laboratorio de Computación 2", "Laboratorio", 25),
            local("l5", "Aula 33", "Aula", 26),
            local("l6", "Aula Especializada 5", "Aula especializada", 45),
        ];

        #[allow(clippy::too_many_arguments)]
        fn asignatura(
            id: &str,
            nombre: &str,
            codigo: &str,
            grupo: &str,
            profesor: Option<&str>,
            encuentros: u32,
            horas: u32,
            tipo: &str,
            local: Option<&str>,
        ) -> Asignatura {
            Asignatura {
                id: id.to_string(),
                nombre: nombre.to_string(),
                codigo: codigo.to_string(),
                grupo: grupo.to_string(),
                profesor: profesor.map(str::to_string),
                encuentros,
                horas,
                tipo: tipo.to_string(),
                local_preferido: local.map(str::to_string),
                observaciones: String::new(),
            }
        }

        let asignaturas = vec![
            asignatura("a1", "Matemática Discreta", "MAT-201", "g1", Some("p1"), 2, 64, "Conferencia", Some("l1")),
            asignatura("a2", "Programación I", "INF-101", "g1", Some("p2"), 3, 96, "Laboratorio", Some("l3")),
            asignatura("a3", "Álgebra Lineal", "MAT-103", "g1", Some("p5"), 1, 48, "Conferencia", Some("l2")),
            asignatura("a4", "Fundamentos de Cálculo", "MAT-110", "g4", Some("p6"), 2, 80, "Conferencia", Some("l6")),
            asignatura("a5", "Geometría Analítica", "MAT-112", "g4", Some("p9"), 1, 48, "Clase práctica", Some("l2")),
            asignatura("a6", "Análisis Matemático I", "MAT-210", "g5", Some("p5"), 3, 96, "Conferencia", Some("l2")),
            asignatura("a7", "Estadística", "MAT-215", "g5", Some("p7"), 1, 48, "Clase práctica", Some("l1")),
            asignatura("a8", "Estructuras de Datos", "INF-203", "g2", Some("p3"), 2, 80, "Clase práctica", Some("l3")),
            asignatura("a9", "Programación Web", "INF-205", "g2", Some("p2"), 2, 64, "Laboratorio", Some("l4")),
            asignatura("a10", "Bases de Datos", "INF-301", "g3", Some("p3"), 2, 64, "Laboratorio", Some("l4")),
            asignatura("a11", "Ingeniería de Software", "INF-305", "g3", Some("p2"), 2, 64, "Seminario", Some("l5")),
            asignatura("a12", "Sistemas Operativos", "INF-303", "g3", Some("p10"), 2, 64, "Laboratorio", Some("l3")),
            asignatura("a13", "Redes de Computadoras", "INF-307", "g3", Some("p1"), 2, 64, "Laboratorio", Some("l4")),
            asignatura("a14", "Inteligencia Artificial", "INF-402", "g3", Some("p2"), 1, 48, "Conferencia", Some("l6")),
            asignatura("a15", "Gestión de Información", "CIN-410", "g6", Some("p8"), 2, 48, "Taller", Some("l6")),
            asignatura("a16", "Metodología de la Investigación", "CIN-412", "g6", None, 1, 32, "Seminario", None),
            asignatura("a17", "Matemática Numérica", "MAT-220", "g5", Some("p2"), 2, 64, "Conferencia", Some("l2")),
            asignatura("a18", "Teoría de Autómatas", "INF-207", "g2", Some("p4"), 2, 64, "Conferencia", Some("l1")),
            asignatura("a19", "Lógica Matemática", "MAT-114", "g4", Some("p7"), 1, 48, "Clase práctica", Some("l5")),
            asignatura("a20", "Grafos y Optimización", "MAT-320", "g5", None, 1, 48, "Conferencia", None),
            asignatura("a21", "Programación Concurrente", "INF-309", "g2", Some("p2"), 1, 48, "Conferencia", Some("l2")),
        ];

        // Colocación de ejemplo: reparte las clases por días y franjas sin repetir docente, grupo
        // ni local, para que el horario inicial sea coherente.
        let mut franjas: Vec<(u8, String)> = Vec::new();
        for dia in 0..DIAS.len() {
            for turno in &turnos {
                franjas.push((u8::try_from(dia).unwrap_or(0), turno.id.clone()));
            }
        }
        let mut ocupado_docente: HashSet<String> = HashSet::new();
        let mut ocupado_grupo: HashSet<String> = HashSet::new();
        let mut ocupado_local: HashSet<String> = HashSet::new();
        let mut lecciones: Vec<Leccion> = Vec::new();
        let mut desplazamiento = 0usize;

        for materia in &asignaturas {
            let Some(docente) = materia.profesor.as_deref() else {
                continue;
            };
            let mut colocadas = 0;
            for paso in 0..franjas.len() {
                if colocadas >= materia.encuentros {
                    break;
                }
                let Some((dia, turno)) = franjas.get((paso + desplazamiento) % franjas.len()) else {
                    break;
                };
                let clave_docente = format!("{dia}|{turno}|{docente}");
                let clave_grupo = format!("{dia}|{turno}|{}", materia.grupo);
                if ocupado_docente.contains(&clave_docente) || ocupado_grupo.contains(&clave_grupo) {
                    continue;
                }
                let clave_local = materia.local_preferido.as_ref().map(|l| format!("{dia}|{turno}|{l}"));
                if clave_local.as_ref().is_some_and(|k| ocupado_local.contains(k)) {
                    continue;
                }
                ocupado_docente.insert(clave_docente);
                ocupado_grupo.insert(clave_grupo);
                if let Some(clave) = clave_local {
                    ocupado_local.insert(clave);
                }
                lecciones.push(Leccion {
                    id: format!("e-{}", lecciones.len() + 1),
                    asignatura: materia.id.clone(),
                    dia: *dia,
                    turno: turno.clone(),
                    local: materia.local_preferido.clone(),
                    nota: String::new(),
                });
                colocadas += 1;
            }
            desplazamiento += 7;
        }

        // Conflicto deliberado: la última clase de Ingeniería de Software cae en la misma franja
        // que una de Programación I, que imparte el mismo docente.
        if let (Some(referencia), Some(duplicada)) =
            (lecciones.iter().find(|l| l.asignatura == "a2").cloned(), lecciones.iter().rposition(|l| l.asignatura == "a11"))
            && let Some(leccion) = lecciones.get_mut(duplicada)
        {
            leccion.dia = referencia.dia;
            leccion.turno = referencia.turno;
        }

        let momento = ahora();
        let anterior = lecciones.iter().take(lecciones.len().saturating_sub(5)).cloned().collect();

        let mut horario = Horario {
            esquema: ESQUEMA,
            universidad: "Universidad de Holguín".to_string(),
            facultad: "Facultad de Informática y Matemática".to_string(),
            curso: "2026-2027".to_string(),
            semestre: "1".to_string(),
            inicio: "2026-09-07".to_string(),
            fin: "2026-12-18".to_string(),
            umbral_semanal: 20,
            jornada_semanal: 44,
            turnos,
            profesores,
            grupos,
            asignaturas,
            locales,
            versiones: vec![
                Version {
                    id: "v2".to_string(),
                    nombre: "Horario vigente (curso 2026-2027)".to_string(),
                    nota: "Versión de trabajo. Al inicio del curso se ajusta con los jefes de departamento.".to_string(),
                    creada: momento.clone(),
                    modificada: momento.clone(),
                    lecciones,
                },
                Version {
                    id: "v1".to_string(),
                    nombre: "Propuesta inicial".to_string(),
                    nota: "Borrador presentado al consejo de facultad antes de los ajustes.".to_string(),
                    creada: momento.clone(),
                    modificada: momento,
                    lecciones: anterior,
                },
            ],
            activa: "v2".to_string(),
        };
        horario.normalizar();
        horario
    }
}

/* ------------------------------------------------------------------ */
/* Deshacer                                                           */
/* ------------------------------------------------------------------ */

/// Cuántos cambios se pueden deshacer.
pub const PASOS_DE_DESHACER: usize = 30;

/// Un cambio ya hecho, con el horario tal como estaba antes.
#[derive(Debug, Clone)]
pub struct Paso {
    pub etiqueta: String,
    pub horario: Horario,
}

/// El camino de vuelta: una copia del horario antes de cada cambio, hasta un límite.
#[derive(Debug, Clone)]
pub struct Historial {
    pasos: Vec<Paso>,
    limite: usize,
}

impl Historial {
    pub fn nuevo(limite: usize) -> Self {
        Historial { pasos: Vec::new(), limite: limite.max(1) }
    }

    /// Guarda cómo estaba el horario antes de un cambio. Al llegar al límite se olvida el paso más
    /// viejo, para que la memoria no crezca sin fin.
    pub fn registrar(&mut self, etiqueta: &str, horario: &Horario) {
        self.pasos.push(Paso { etiqueta: etiqueta.to_string(), horario: horario.clone() });
        while self.pasos.len() > self.limite {
            self.pasos.remove(0);
        }
    }

    /// Devuelve el horario anterior y lo quita de la lista.
    pub fn deshacer(&mut self) -> Option<Paso> {
        self.pasos.pop()
    }

    pub fn puede_deshacer(&self) -> bool {
        !self.pasos.is_empty()
    }

    /// Qué haría «Deshacer», para el botón.
    pub fn etiqueta(&self) -> Option<&str> {
        self.pasos.last().map(|paso| paso.etiqueta.as_str())
    }

    pub fn pasos(&self) -> usize {
        self.pasos.len()
    }
}

// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conflictos del horario, carga y sobrecarga docente, indicadores y generación automática.
//!
//! Las reglas duras son las que invalidan un horario (docente, grupo o local repetidos en una
//! franja, y disponibilidad declarada); las blandas se avisan (capacidad del local, encuentros
//! incompletos, sobrecarga). La generación es una heurística golosa: coloca primero la asignatura
//! con menos franjas posibles y respeta la disponibilidad de cada docente.

use std::collections::{BTreeMap, HashSet};

use crate::modelo::{DIAS, Horario, Leccion, minutos_de, nuevo_id};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nivel {
    Error,
    Aviso,
}

/// Una franja libre a la que mover una clase, para que el aviso traiga la solución y no solo el
/// problema: la pantalla ofrece el botón con este texto y la mueve al pulsarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sugerencia {
    /// La lección que conviene mover.
    pub leccion: String,
    pub dia: u8,
    pub turno: String,
    pub texto: String,
}

/// Una situación del horario que hay que resolver (error) o revisar (aviso).
#[derive(Debug, Clone, PartialEq)]
pub struct Conflicto {
    pub nivel: Nivel,
    pub tipo: &'static str,
    pub titulo: String,
    pub detalle: String,
    pub lecciones: Vec<String>,
    /// Dónde mover una de las clases que chocan, cuando hay una franja libre.
    pub sugerencia: Option<Sugerencia>,
}

impl Conflicto {
    pub fn es_error(&self) -> bool {
        self.nivel == Nivel::Error
    }

    fn error(tipo: &'static str, titulo: &str, detalle: String, lecciones: Vec<String>) -> Self {
        Conflicto { nivel: Nivel::Error, tipo, titulo: titulo.to_string(), detalle, lecciones, sugerencia: None }
    }

    fn aviso(tipo: &'static str, titulo: &str, detalle: String, lecciones: Vec<String>) -> Self {
        Conflicto { nivel: Nivel::Aviso, tipo, titulo: titulo.to_string(), detalle, lecciones, sugerencia: None }
    }

    fn con_sugerencia(mut self, sugerencia: Option<Sugerencia>) -> Self {
        self.sugerencia = sugerencia;
        self
    }
}

fn franja_texto(horario: &Horario, dia: u8, turno: &str) -> String {
    let franja = horario.turno(turno);
    format!(
        "{} {}–{}",
        DIAS.get(dia as usize).copied().unwrap_or("Día desconocido"),
        franja.map(|f| f.inicio.as_str()).unwrap_or(""),
        franja.map(|f| f.fin.as_str()).unwrap_or("")
    )
    .trim()
    .to_string()
}

fn nombre_clase(horario: &Horario, leccion: &Leccion) -> String {
    let etiqueta = horario.etiqueta(leccion);
    format!("{} ({})", etiqueta.asignatura, etiqueta.grupo)
}

/// Una clase puesta en el tiempo: qué día y entre qué minutos del día.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ventana {
    dia: u8,
    desde: u32,
    hasta: u32,
}

impl Ventana {
    /// Dos clases se pisan si son del mismo día y sus horas se cruzan de verdad: una que acaba a
    /// las 09:40 y otra que empieza a las 09:40 no se pisan.
    fn se_pisa(&self, otra: &Self) -> bool {
        self.dia == otra.dia && self.desde < otra.hasta && otra.desde < self.hasta
    }
}

/// La hora de una franja en un día, leída del horario.
fn ventana_en(horario: &Horario, dia: u8, turno: &str) -> Option<Ventana> {
    let franja = horario.turno(turno)?;
    let desde = minutos_de(&franja.inicio)?;
    let hasta = minutos_de(&franja.fin)?;
    (hasta > desde).then_some(Ventana { dia, desde, hasta })
}

/// La hora de la clase, leída de la franja que la acompaña en el horario.
fn ventana(horario: &Horario, leccion: &Leccion) -> Option<Ventana> {
    ventana_en(horario, leccion.dia, &leccion.turno)
}

/// Las clases de una misma clave (un docente, un grupo, un local) que se pisan entre sí, agrupadas:
/// una lista por choque, aunque sean tres clases encadenadas, y sin repetir una clase en dos
/// choques de la misma clave.
fn choques(horario: &Horario, clave: impl Fn(&Leccion) -> Option<String>) -> Vec<Vec<&Leccion>> {
    let mut por_clave: BTreeMap<String, Vec<(&Leccion, Ventana)>> = BTreeMap::new();
    for leccion in horario.lecciones() {
        let Some(clave) = clave(leccion) else { continue };
        let Some(ventana) = ventana(horario, leccion) else { continue };
        por_clave.entry(clave).or_default().push((leccion, ventana));
    }
    let mut salida = Vec::new();
    for clases in por_clave.values() {
        let mut visto = vec![false; clases.len()];
        for primero in 0..clases.len() {
            if visto.get(primero).copied().unwrap_or(true) {
                continue;
            }
            if let Some(marca) = visto.get_mut(primero) {
                *marca = true;
            }
            let mut grupo = vec![primero];
            let mut siguiente = 0;
            while siguiente < grupo.len() {
                let actual = grupo.get(siguiente).copied().unwrap_or(0);
                for otro in 0..clases.len() {
                    if visto.get(otro).copied().unwrap_or(true) {
                        continue;
                    }
                    let pisa = match (clases.get(actual), clases.get(otro)) {
                        (Some(a), Some(b)) => a.1.se_pisa(&b.1),
                        _ => false,
                    };
                    if pisa {
                        if let Some(marca) = visto.get_mut(otro) {
                            *marca = true;
                        }
                        grupo.push(otro);
                    }
                }
                siguiente += 1;
            }
            if grupo.len() > 1 {
                salida.push(grupo.into_iter().filter_map(|i| clases.get(i).map(|(leccion, _)| *leccion)).collect());
            }
        }
    }
    salida
}

/// La primera franja en la que la clase cabría sin chocar: el docente, su grupo y su local libres
/// a esa hora, y el docente sin haberla declarado bloqueada. Se prefiere otro día, porque mover la
/// clase dentro del mismo día deja el hueco donde estaba.
fn franja_libre(horario: &Horario, leccion: &Leccion) -> Option<(u8, String)> {
    let materia = horario.asignatura(&leccion.asignatura)?;
    let docente = materia.profesor.clone();
    let bloqueos: Vec<String> = docente.as_deref().and_then(|id| horario.profesor(id)).map(|p| p.bloqueos.clone()).unwrap_or_default();

    let mut candidatas: Vec<(u8, String)> = Vec::new();
    for (indice, _) in DIAS.iter().enumerate() {
        let dia = u8::try_from(indice).unwrap_or(0);
        for turno in &horario.turnos {
            if dia == leccion.dia && turno.id == leccion.turno {
                continue;
            }
            candidatas.push((dia, turno.id.clone()));
        }
    }
    candidatas.sort_by_key(|(dia, _)| u8::from(*dia == leccion.dia));

    let mut ocupadas: Vec<(&Leccion, Ventana)> = Vec::new();
    for otra in horario.lecciones() {
        if otra.id == leccion.id {
            continue;
        }
        if let Some(suya) = ventana(horario, otra) {
            ocupadas.push((otra, suya));
        }
    }

    for (dia, turno) in candidatas {
        let Some(candidata) = ventana_en(horario, dia, &turno) else {
            continue;
        };
        if bloqueos.iter().any(|b| bloqueo_se_pisa(horario, b, &candidata)) {
            continue;
        }
        let ocupada = ocupadas.iter().any(|(otra, ventana)| {
            let Some(otra_materia) = horario.asignatura(&otra.asignatura) else {
                return false;
            };
            let mismo_docente = docente.is_some() && otra_materia.profesor == docente;
            let mismo_grupo = otra_materia.grupo == materia.grupo;
            let mismo_local = leccion.local.is_some() && otra.local == leccion.local;
            (mismo_docente || mismo_grupo || mismo_local) && ventana.se_pisa(&candidata)
        });
        if !ocupada {
            return Some((dia, turno));
        }
    }
    None
}

/// La clase que se puede mover y la franja a la que moverla, con el texto que lee el dueño.
fn sugerencia_para(horario: &Horario, grupo: &[&Leccion]) -> Option<Sugerencia> {
    for leccion in grupo {
        let Some((dia, turno)) = franja_libre(horario, leccion) else {
            continue;
        };
        let franja = horario.turno(&turno);
        let nombre_dia = DIAS.get(usize::from(dia)).copied().unwrap_or("otro día").to_lowercase();
        let texto = format!(
            "Mover «{}» a {} {}–{}",
            nombre_clase(horario, leccion),
            nombre_dia,
            franja.map(|f| f.inicio.as_str()).unwrap_or(""),
            franja.map(|f| f.fin.as_str()).unwrap_or("")
        );
        return Some(Sugerencia { leccion: leccion.id.clone(), dia, turno, texto });
    }
    None
}

/// Cada clase del choque con su nombre y su hora: es lo que hay que ver para resolverlo.
fn detalle_choque(horario: &Horario, grupo: &[&Leccion]) -> String {
    grupo
        .iter()
        .map(|leccion| format!("{} en {}", nombre_clase(horario, leccion), franja_texto(horario, leccion.dia, &leccion.turno)))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Si una franja bloqueada por el docente se cruza con la clase: una clase de 09:00 a 10:40 no cabe
/// en una franja bloqueada de 08:00 a 09:40.
fn bloqueo_se_pisa(horario: &Horario, bloqueo: &str, clase: &Ventana) -> bool {
    let Some((dia, turno)) = bloqueo.split_once('|') else { return false };
    let Ok(dia) = dia.trim().parse::<u8>() else { return false };
    ventana_en(horario, dia, turno.trim()).is_some_and(|franja| franja.se_pisa(clase))
}

/// La franja en que el docente declaró que no puede dar clases, cuando la clase cae dentro o se
/// cruza con ella.
fn franja_bloqueada(horario: &Horario, bloqueos: &[String], leccion: &Leccion) -> Option<String> {
    let clase = ventana(horario, leccion);
    for bloqueo in bloqueos {
        let Some((dia, turno)) = bloqueo.split_once('|') else { continue };
        let Ok(dia) = dia.trim().parse::<u8>() else { continue };
        let turno = turno.trim();
        let coincide = match clase {
            Some(clase) => bloqueo_se_pisa(horario, bloqueo, &clase),
            None => dia == leccion.dia && turno == leccion.turno,
        };
        if coincide {
            return Some(franja_texto(horario, leccion.dia, turno));
        }
    }
    None
}

/// Todo lo que está mal o merece revisión en la versión activa, con los errores primero.
pub fn conflictos(horario: &Horario) -> Vec<Conflicto> {
    let lecciones = horario.lecciones();
    let mut salida = Vec::new();

    for grupo in choques(horario, |clase| horario.asignatura(&clase.asignatura).and_then(|a| a.profesor.clone())) {
        let docente = grupo
            .first()
            .and_then(|clase| horario.asignatura(&clase.asignatura))
            .and_then(|a| a.profesor.as_deref())
            .and_then(|id| horario.profesor(id));
        salida.push(
            Conflicto::error(
                "docente",
                "Docente en dos clases a la vez",
                format!(
                    "{} tiene {} clases que se pisan: {}.",
                    docente.map(|p| p.nombre.as_str()).unwrap_or("Un docente"),
                    grupo.len(),
                    detalle_choque(horario, &grupo)
                ),
                grupo.iter().map(|l| l.id.clone()).collect(),
            )
            .con_sugerencia(sugerencia_para(horario, &grupo)),
        );
    }

    for choque in choques(horario, |clase| horario.asignatura(&clase.asignatura).map(|a| a.grupo.clone())) {
        let grupo = choque.first().and_then(|clase| horario.asignatura(&clase.asignatura)).and_then(|a| horario.grupo(&a.grupo));
        salida.push(
            Conflicto::error(
                "grupo",
                "Grupo con dos asignaturas a la vez",
                format!(
                    "El grupo {} tiene {} clases que se pisan: {}.",
                    grupo.map(|g| g.nombre.as_str()).unwrap_or("desconocido"),
                    choque.len(),
                    detalle_choque(horario, &choque)
                ),
                choque.iter().map(|l| l.id.clone()).collect(),
            )
            .con_sugerencia(sugerencia_para(horario, &choque)),
        );
    }

    for choque in choques(horario, |clase| clase.local.clone()) {
        let local = choque.first().and_then(|clase| clase.local.as_deref()).and_then(|id| horario.local(id));
        salida.push(
            Conflicto::error(
                "local",
                "Local ocupado por dos grupos",
                format!(
                    "El local {} está asignado a {} clases que se pisan: {}.",
                    local.map(|l| l.nombre.as_str()).unwrap_or("desconocido"),
                    choque.len(),
                    detalle_choque(horario, &choque)
                ),
                choque.iter().map(|l| l.id.clone()).collect(),
            )
            .con_sugerencia(sugerencia_para(horario, &choque)),
        );
    }

    // Disponibilidad declarada por el docente.
    for leccion in lecciones {
        let Some(docente) = horario.asignatura(&leccion.asignatura).and_then(|a| a.profesor.as_deref()).and_then(|id| horario.profesor(id)) else {
            continue;
        };
        let Some(bloqueada) = franja_bloqueada(horario, &docente.bloqueos, leccion) else {
            continue;
        };
        salida.push(Conflicto::error(
            "disponibilidad",
            "Clase en una franja no disponible del docente",
            format!("{} declaró que no puede impartir clases en {} y tiene ahí {}.", docente.nombre, bloqueada, nombre_clase(horario, leccion)),
            vec![leccion.id.clone()],
        ));
    }

    // Capacidad del local frente a la matrícula del grupo (una vez por local y grupo).
    let mut avisados: HashSet<String> = HashSet::new();
    for leccion in lecciones {
        let Some(local) = leccion.local.as_deref().and_then(|id| horario.local(id)) else {
            continue;
        };
        let Some(grupo) = horario.asignatura(&leccion.asignatura).and_then(|a| horario.grupo(&a.grupo)) else {
            continue;
        };
        if local.capacidad >= grupo.matricula {
            continue;
        }
        let clave = format!("{}|{}", local.id, grupo.id);
        if !avisados.insert(clave) {
            continue;
        }
        salida.push(Conflicto::aviso(
            "capacidad",
            "Local con capacidad insuficiente",
            format!("{} admite {} estudiantes y el grupo {} tiene {}.", local.nombre, local.capacidad, grupo.nombre, grupo.matricula),
            vec![leccion.id.clone()],
        ));
    }

    // Cobertura: asignaturas sin docente responsable.
    for materia in &horario.asignaturas {
        if materia.profesor.is_some() {
            continue;
        }
        let grupo = horario.grupo(&materia.grupo).map(|g| g.nombre.as_str()).unwrap_or("sin grupo");
        salida.push(Conflicto::error(
            "cobertura",
            "Asignatura sin docente",
            format!("«{}» ({}) no tiene docente asignado, por lo que no puede ubicarse en el horario.", materia.nombre, grupo),
            Vec::new(),
        ));
    }

    // Encuentros programados frente a los que exige la asignatura.
    let mut colocadas: BTreeMap<&str, u32> = BTreeMap::new();
    for leccion in lecciones {
        *colocadas.entry(leccion.asignatura.as_str()).or_insert(0) += 1;
    }
    for materia in &horario.asignaturas {
        let ubicadas = colocadas.get(materia.id.as_str()).copied().unwrap_or(0);
        if ubicadas < materia.encuentros {
            salida.push(Conflicto::aviso(
                "encuentros",
                "Faltan encuentros por ubicar",
                format!("«{}» exige {} encuentro(s) semanales y tiene {} en el horario.", materia.nombre, materia.encuentros, ubicadas),
                Vec::new(),
            ));
        } else if ubicadas > materia.encuentros {
            salida.push(Conflicto::aviso(
                "encuentros",
                "Encuentros de más",
                format!("«{}» exige {} encuentro(s) semanales y tiene {} en el horario.", materia.nombre, materia.encuentros, ubicadas),
                Vec::new(),
            ));
        }
    }

    // Sobrecarga docente.
    for fila in carga(horario).filas {
        if fila.sobrecarga == 0 {
            continue;
        }
        salida.push(Conflicto::aviso(
            "sobrecarga",
            "Docente por encima de su umbral de carga",
            format!(
                "{} acumula {} h semanales frente a grupo y su umbral es {} h (sobrecarga de {} h por semana).",
                fila.nombre, fila.horas, fila.umbral, fila.sobrecarga
            ),
            Vec::new(),
        ));
    }

    salida.sort_by_key(|conflicto| if conflicto.es_error() { 0 } else { 1 });
    salida
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoCarga {
    Normal,
    Limite,
    Sobrecarga,
}

/// La carga docente de un profesor en la versión activa.
#[derive(Debug, Clone, PartialEq)]
pub struct FilaCarga {
    pub id: String,
    pub nombre: String,
    pub categoria: String,
    pub departamento: String,
    pub correo: String,
    pub asignaturas: usize,
    pub encuentros: u32,
    pub horas: u32,
    pub umbral: u32,
    pub sobrecarga: u32,
    pub huecos: u32,
    pub horas_periodo: u32,
    pub sobrecarga_periodo: u32,
    pub estado: EstadoCarga,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Carga {
    pub filas: Vec<FilaCarga>,
    pub total_horas: u32,
    pub promedio: f64,
    pub desviacion_media: f64,
    pub en_sobrecarga: usize,
    pub sobrecarga_total: u32,
    pub semanas: u32,
}

fn huecos(lecciones: &[&Leccion], horario: &Horario) -> u32 {
    let mut total = 0;
    for dia in 0..DIAS.len() {
        let mut indices: Vec<usize> =
            lecciones.iter().filter(|l| l.dia as usize == dia).filter_map(|l| horario.turnos.iter().position(|t| t.id == l.turno)).collect();
        indices.sort_unstable();
        indices.dedup();
        let (Some(primero), Some(ultimo)) = (indices.first(), indices.last()) else {
            continue;
        };
        let ocupadas = u32::try_from(indices.len()).unwrap_or(0);
        let rango = u32::try_from(ultimo.saturating_sub(*primero) + 1).unwrap_or(0);
        total += rango.saturating_sub(ocupadas);
    }
    total
}

/// Horas frente a grupo, umbral y sobrecarga de cada docente.
pub fn carga(horario: &Horario) -> Carga {
    let lecciones = horario.lecciones();
    let semanas = horario.semanas();
    let mut filas = Vec::new();

    for docente in &horario.profesores {
        let propias: Vec<&Leccion> = lecciones
            .iter()
            .filter(|leccion| horario.asignatura(&leccion.asignatura).and_then(|a| a.profesor.as_deref()) == Some(docente.id.as_str()))
            .collect();
        let horas: u32 = propias.iter().map(|l| horario.carga_por_turno(&l.turno)).sum();
        let umbral = docente.umbral_efectivo(horario.umbral_semanal);
        let mut asignaturas: Vec<&str> = propias.iter().map(|l| l.asignatura.as_str()).collect();
        asignaturas.sort_unstable();
        asignaturas.dedup();
        let sobrecarga = horas.saturating_sub(umbral);
        let estado = if sobrecarga > 0 {
            EstadoCarga::Sobrecarga
        } else if horas >= umbral {
            EstadoCarga::Limite
        } else {
            EstadoCarga::Normal
        };
        filas.push(FilaCarga {
            id: docente.id.clone(),
            nombre: docente.nombre.clone(),
            categoria: docente.categoria.clone(),
            departamento: docente.departamento.clone(),
            correo: docente.correo.clone(),
            asignaturas: asignaturas.len(),
            encuentros: u32::try_from(propias.len()).unwrap_or(0),
            horas,
            umbral,
            sobrecarga,
            huecos: huecos(&propias, horario),
            horas_periodo: horas.saturating_mul(semanas),
            sobrecarga_periodo: sobrecarga.saturating_mul(semanas),
            estado,
        });
    }

    filas.sort_by(|a, b| b.horas.cmp(&a.horas).then_with(|| a.nombre.cmp(&b.nombre)));
    let total_horas: u32 = filas.iter().map(|f| f.horas).sum();
    let promedio = if filas.is_empty() { 0.0 } else { f64::from(total_horas) / filas.len() as f64 };
    let desviacion_media =
        if filas.is_empty() { 0.0 } else { filas.iter().map(|f| (f64::from(f.horas) - promedio).abs()).sum::<f64>() / filas.len() as f64 };
    Carga {
        en_sobrecarga: filas.iter().filter(|f| f.sobrecarga > 0).count(),
        sobrecarga_total: filas.iter().map(|f| f.sobrecarga).sum(),
        filas,
        total_horas,
        promedio,
        desviacion_media,
        semanas,
    }
}

/// Lo que resume la pantalla principal y los informes.
#[derive(Debug, Clone, PartialEq)]
pub struct Indicadores {
    pub profesores: usize,
    pub grupos: usize,
    pub asignaturas: usize,
    pub locales: usize,
    pub lecciones: usize,
    pub horas_semana: u32,
    pub errores: usize,
    pub avisos: usize,
    pub con_docente: usize,
    pub cobertura: u32,
    pub docentes_sobrecarga: usize,
    pub sobrecarga_total: u32,
    pub promedio_horas: f64,
    pub desviacion_media: f64,
    pub semanas: u32,
    pub sin_local: usize,
}

pub fn indicadores(horario: &Horario) -> Indicadores {
    let lecciones = horario.lecciones();
    let carga = carga(horario);
    let conflictos = conflictos(horario);
    let con_docente = horario.asignaturas.iter().filter(|a| a.profesor.is_some()).count();
    let total = horario.asignaturas.len();
    Indicadores {
        profesores: horario.profesores.len(),
        grupos: horario.grupos.len(),
        asignaturas: total,
        locales: horario.locales.len(),
        lecciones: lecciones.len(),
        horas_semana: lecciones.iter().map(|l| horario.carga_por_turno(&l.turno)).sum(),
        errores: conflictos.iter().filter(|c| c.es_error()).count(),
        avisos: conflictos.iter().filter(|c| !c.es_error()).count(),
        con_docente,
        cobertura: con_docente.saturating_mul(100).checked_div(total).map_or(100, |c| u32::try_from(c).unwrap_or(0)),
        docentes_sobrecarga: carga.en_sobrecarga,
        sobrecarga_total: carga.sobrecarga_total,
        promedio_horas: carga.promedio,
        desviacion_media: carga.desviacion_media,
        semanas: carga.semanas,
        sin_local: lecciones.iter().filter(|l| l.local.is_none()).count(),
    }
}

/// Una asignatura que no se pudo completar en la propuesta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoColocada {
    pub asignatura: String,
    pub grupo: String,
    pub faltan: u32,
    pub motivo: String,
}

/// El resultado de generar: las lecciones que quedarían en la versión activa.
#[derive(Debug, Clone, PartialEq)]
pub struct Propuesta {
    pub lecciones: Vec<Leccion>,
    pub colocadas: usize,
    pub no_colocadas: Vec<NoColocada>,
    pub horas_nuevas: u32,
}

/// Propone un horario: completa las clases que faltan o rehace todas (`regenerar`).
pub fn generar(horario: &Horario, regenerar: bool) -> Propuesta {
    let base: Vec<Leccion> = if regenerar { Vec::new() } else { horario.lecciones().to_vec() };

    let mut docente_ocupado: HashSet<String> = HashSet::new();
    let mut grupo_ocupado: HashSet<String> = HashSet::new();
    let mut local_ocupado: HashSet<String> = HashSet::new();
    let mut conteo: BTreeMap<String, u32> = BTreeMap::new();

    for leccion in &base {
        registrar(horario, leccion, &mut docente_ocupado, &mut grupo_ocupado, &mut local_ocupado);
        *conteo.entry(leccion.asignatura.clone()).or_insert(0) += 1;
    }

    let mut franjas: Vec<(u8, String)> = Vec::new();
    for dia in 0..DIAS.len() {
        for turno in &horario.turnos {
            franjas.push((u8::try_from(dia).unwrap_or(0), turno.id.clone()));
        }
    }

    let mut pendientes: Vec<(usize, u32)> = Vec::new();
    for (indice, materia) in horario.asignaturas.iter().enumerate() {
        if materia.profesor.is_none() || materia.encuentros == 0 {
            continue;
        }
        let faltan = materia.encuentros.saturating_sub(conteo.get(&materia.id).copied().unwrap_or(0));
        if faltan > 0 {
            pendientes.push((indice, faltan));
        }
    }
    // Primero la asignatura con menos franjas posibles (la más difícil de ubicar).
    pendientes.sort_by_key(|(indice, _)| {
        horario
            .asignaturas
            .get(*indice)
            .map(|materia| franjas_libres(horario, materia, &franjas, &docente_ocupado, &grupo_ocupado).len())
            .unwrap_or(0)
    });

    let mut nuevas: Vec<Leccion> = Vec::new();
    let mut no_colocadas = Vec::new();

    for (indice, faltan) in pendientes {
        let Some(materia) = horario.asignaturas.get(indice) else {
            continue;
        };
        let Some(docente) = materia.profesor.clone() else {
            continue;
        };
        let grupo = horario.grupo(&materia.grupo).map(|g| g.nombre.clone()).unwrap_or_default();
        let matricula = horario.grupo(&materia.grupo).map(|g| g.matricula).unwrap_or(0);
        let mut colocadas = 0;
        for _ in 0..faltan {
            let mut libres = franjas_libres(horario, materia, &franjas, &docente_ocupado, &grupo_ocupado);
            if libres.is_empty() {
                break;
            }
            let dias_usados: Vec<u8> = nuevas.iter().filter(|l| l.asignatura == materia.id).map(|l| l.dia).collect();
            libres.sort_by_key(|(dia, turno)| {
                let repetido = dias_usados.contains(dia);
                let local_ocupado_ya =
                    materia.local_preferido.as_ref().map(|local| local_ocupado.contains(&format!("{dia}|{turno}|{local}"))).unwrap_or(false);
                (u8::from(repetido), u8::from(local_ocupado_ya), *dia)
            });
            let Some((dia, turno)) = libres.first().cloned() else {
                break;
            };
            let local = elegir_local(horario, materia, dia, &turno, matricula, &local_ocupado);
            let leccion = Leccion { id: nuevo_id("e"), asignatura: materia.id.clone(), dia, turno, local, nota: String::new() };
            registrar(horario, &leccion, &mut docente_ocupado, &mut grupo_ocupado, &mut local_ocupado);
            nuevas.push(leccion);
            colocadas += 1;
        }
        if colocadas < faltan {
            no_colocadas.push(NoColocada {
                asignatura: materia.nombre.clone(),
                grupo,
                faltan: faltan - colocadas,
                motivo: if colocadas == 0 {
                    format!("No queda ninguna franja libre para {} en el grupo {}.", docente, materia.nombre)
                } else {
                    "Se agotaron las franjas libres compatibles.".to_string()
                },
            });
        }
    }

    let horas_nuevas = nuevas.iter().map(|l| horario.carga_por_turno(&l.turno)).sum();
    let mut lecciones = base;
    lecciones.extend(nuevas.iter().cloned());
    Propuesta { lecciones, colocadas: nuevas.len(), no_colocadas, horas_nuevas }
}

fn registrar(
    horario: &Horario,
    leccion: &Leccion,
    docente_ocupado: &mut HashSet<String>,
    grupo_ocupado: &mut HashSet<String>,
    local_ocupado: &mut HashSet<String>,
) {
    if let Some(materia) = horario.asignatura(&leccion.asignatura) {
        if let Some(docente) = &materia.profesor {
            docente_ocupado.insert(format!("{}|{}|{}", leccion.dia, leccion.turno, docente));
        }
        grupo_ocupado.insert(format!("{}|{}|{}", leccion.dia, leccion.turno, materia.grupo));
    }
    if let Some(local) = &leccion.local {
        local_ocupado.insert(format!("{}|{}|{}", leccion.dia, leccion.turno, local));
    }
}

fn franjas_libres(
    horario: &Horario,
    materia: &crate::modelo::Asignatura,
    franjas: &[(u8, String)],
    docente_ocupado: &HashSet<String>,
    grupo_ocupado: &HashSet<String>,
) -> Vec<(u8, String)> {
    let Some(docente) = materia.profesor.as_deref() else {
        return Vec::new();
    };
    let disponible = horario.profesor(docente);
    franjas
        .iter()
        .filter(|(dia, turno)| {
            if docente_ocupado.contains(&format!("{dia}|{turno}|{docente}")) {
                return false;
            }
            if grupo_ocupado.contains(&format!("{dia}|{turno}|{}", materia.grupo)) {
                return false;
            }
            match disponible {
                Some(profesor) => !profesor.bloqueos.iter().any(|b| *b == format!("{dia}|{turno}")),
                None => false,
            }
        })
        .cloned()
        .collect()
}

fn elegir_local(
    horario: &Horario,
    materia: &crate::modelo::Asignatura,
    dia: u8,
    turno: &str,
    matricula: u32,
    local_ocupado: &HashSet<String>,
) -> Option<String> {
    if let Some(preferido) = materia.local_preferido.as_deref().and_then(|id| horario.local(id)) {
        let libre = !local_ocupado.contains(&format!("{dia}|{turno}|{}", preferido.id));
        if libre && preferido.capacidad >= matricula {
            return Some(preferido.id.clone());
        }
    }
    horario
        .locales
        .iter()
        .find(|local| !local_ocupado.contains(&format!("{dia}|{turno}|{}", local.id)) && local.capacidad >= matricula)
        .map(|local| local.id.clone())
}

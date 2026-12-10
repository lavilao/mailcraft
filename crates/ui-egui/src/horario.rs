// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! The timetable screen: the week grid with its lessons, the clashes and the teaching load beside
//! it, the forms that keep teachers, subject-groups and lessons, the versions of the plan, and the
//! HTML, iCalendar and centre-mail exports. Spanish throughout, in the Universidad de Holguín's
//! colours, with controls made large for a claustrum that reads them at a distance.

use egui::{Color32, FontId, RichText, TextStyle, Ui};
use mailcraft_horario::analisis::{self, Carga, EstadoCarga, FilaCarga, Propuesta};
use mailcraft_horario::exportar::{self, Correo};
use mailcraft_horario::modelo::{
    Apertura, Asignatura, CARRERAS, CATEGORIAS, DEPARTAMENTOS, DIAS, Etiqueta, Filtro, Historial, Horario, Leccion, PASOS_DE_DESHACER, Profesor,
    TIPOS_ACTIVIDAD, Turno, nuevo_id,
};

use crate::MailApp;

/// The university's navy, its lime and the paper the timetable is drawn on.
const AZUL: Color32 = Color32::from_rgb(0x22, 0x2E, 0x58);
const VERDE: Color32 = Color32::from_rgb(0x92, 0xB9, 0x21);
const VERDE_OSCURO: Color32 = Color32::from_rgb(0x44, 0x5C, 0x08);
const CREMA: Color32 = Color32::from_rgb(0xF5, 0xF7, 0xF0);
const TINTA: Color32 = Color32::from_rgb(0x1B, 0x22, 0x33);
const ROJO: Color32 = Color32::from_rgb(0xB0, 0x26, 0x1E);
const AMBAR: Color32 = Color32::from_rgb(0x86, 0x58, 0x00);
const BORDE: Color32 = Color32::from_rgb(0xD3, 0xDA, 0xC6);
const TENUE: Color32 = Color32::from_rgb(0x5C, 0x66, 0x5A);

/// Which of the screen's sections is in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seccion {
    Horario,
    Docentes,
    Asignaturas,
    Versiones,
    Exportar,
}

impl Seccion {
    const TODAS: [Seccion; 5] = [Seccion::Horario, Seccion::Docentes, Seccion::Asignaturas, Seccion::Versiones, Seccion::Exportar];

    fn nombre(self) -> &'static str {
        match self {
            Seccion::Horario => "Horario",
            Seccion::Docentes => "Docentes",
            Seccion::Asignaturas => "Asignaturas",
            Seccion::Versiones => "Versiones",
            Seccion::Exportar => "Exportar",
        }
    }
}

/// The form open over the window, if any. Its indices pick from the lists in [`modelo`]; 0 in a
/// list that has a "none" is that none.
#[derive(Clone, Debug)]
pub enum Formulario {
    Docente {
        id: Option<String>,
        nombre: String,
        categoria: usize,
        departamento: usize,
        correo: String,
        umbral: String,
    },
    Asignatura {
        id: Option<String>,
        nombre: String,
        codigo: String,
        grupo: usize,
        profesor: usize,
        encuentros: String,
        horas: String,
        tipo: usize,
        local: usize,
        observaciones: String,
    },
    Leccion {
        id: Option<String>,
        asignatura: usize,
        dia: usize,
        turno: usize,
        local: usize,
        nota: String,
    },
    Version {
        nombre: String,
        nota: String,
    },
}

/// What the window is about to delete, once the owner says so.
#[derive(Clone, Debug)]
pub enum Borrado {
    Docente(String, String),
    Asignatura(String, String),
    Leccion(String, String),
    Version(String, String),
}

/// The generator's state in the window: the plan, the section in front, what is being filled in.
pub struct HorarioApp {
    pub horario: Horario,
    pub seccion: Seccion,
    pub filtro: Filtro,
    pub ruta: std::path::PathBuf,
    pub aviso: Option<String>,
    pub form: Option<Formulario>,
    pub borrar: Option<Borrado>,
    pub propuesta: Option<Propuesta>,
    pub ultimo_html: Option<String>,
    pub ultimo_ics: Option<String>,
    pub ultimo_correo: Option<Correo>,
    /// Set when the file on disk exists but could not be read: the plan is not written over it.
    pub danado: Option<String>,
    pub historial: Historial,
}

impl HorarioApp {
    pub fn nuevo() -> Self {
        let ruta = std::env::current_dir().map(|dir| dir.join("horario-uho.json")).unwrap_or_else(|_| std::path::PathBuf::from("horario-uho.json"));
        Self::desde(ruta)
    }

    /// Opens the plan at `ruta`. A file that cannot be read is never overwritten: the window shows
    /// the example, says why, and waits for the owner to pick the backup or a fresh plan.
    pub(crate) fn desde(ruta: std::path::PathBuf) -> Self {
        let (horario, danado, existe) = match mailcraft_horario::modelo::abrir(&ruta) {
            Apertura::Nueva => (Horario::demo(), None, false),
            Apertura::Cargado(horario) => (*horario, None, true),
            Apertura::Danado(mensaje) => (Horario::demo(), Some(mensaje), true),
        };
        let mut app = HorarioApp {
            horario,
            seccion: Seccion::Horario,
            filtro: Filtro::Todo,
            ruta,
            aviso: None,
            form: None,
            borrar: None,
            propuesta: None,
            ultimo_html: None,
            ultimo_ics: None,
            ultimo_correo: None,
            danado,
            historial: Historial::nuevo(PASOS_DE_DESHACER),
        };
        if !existe {
            app.guardar();
        }
        app
    }

    /// Writes the plan beside the data file, and says so when it could not. Returns whether the
    /// file was written, so a caller can keep the error message instead of its own notice.
    pub(crate) fn guardar(&mut self) -> bool {
        if self.danado.is_some() {
            self.aviso = Some("El archivo del horario no se pudo leer. Elige qué hacer con él antes de guardar.".into());
            return false;
        }
        match self.horario.guardar_seguro(&self.ruta) {
            Ok(()) => true,
            Err(e) => {
                self.aviso = Some(format!("No se pudo guardar el horario: {e}"));
                false
            }
        }
    }

    /// Keeps how the plan was before a change, so it can be undone.
    fn recuerdo(&mut self, etiqueta: &str) {
        self.historial.registrar(etiqueta, &self.horario);
    }

    /// Goes back to the plan as it was before the last change and writes it.
    pub(crate) fn deshacer(&mut self) {
        let Some(paso) = self.historial.deshacer() else {
            self.nota("No hay ningún cambio que deshacer.");
            return;
        };
        self.horario = paso.horario;
        if self.guardar() {
            self.nota(format!("Deshecho: {}. El horario quedó guardado.", paso.etiqueta));
        }
    }

    /// Reads the previous save back. The damaged file is moved aside first, so the backup is not
    /// replaced by it on the way in.
    pub(crate) fn usar_respaldo(&mut self) {
        let respaldo = match Horario::cargar_respaldo(&self.ruta) {
            Ok(horario) => horario,
            Err(e) => {
                self.nota(format!("La copia de seguridad no se pudo leer: {e}"));
                return;
            }
        };
        match Horario::apartar(&self.ruta) {
            Ok(destino) => {
                self.horario = respaldo;
                self.danado = None;
                self.historial = Historial::nuevo(PASOS_DE_DESHACER);
                if self.guardar() {
                    self.nota(format!(
                        "Se abrió la copia de seguridad. El archivo dañado quedó en {}. El último cambio hecho antes de abrirla se perdió.",
                        destino.display()
                    ));
                }
            }
            Err(e) => self.nota(format!("No se pudo apartar el archivo dañado: {e}")),
        }
    }

    /// Starts a plan from the example, keeping the damaged file with a `.danado` suffix.
    pub(crate) fn apartar_danado(&mut self) {
        match Horario::apartar(&self.ruta) {
            Ok(destino) => {
                self.danado = None;
                if self.guardar() {
                    self.nota(format!("El archivo dañado quedó en {}. Se empezó un horario nuevo con lo que había en pantalla.", destino.display()));
                }
            }
            Err(e) => self.nota(format!("No se pudo apartar el archivo dañado: {e}")),
        }
    }

    fn nota(&mut self, texto: impl Into<String>) {
        self.aviso = Some(texto.into());
    }

    /* ------------------------------------------------------------------ */
    /* Teachers                                                            */
    /* ------------------------------------------------------------------ */

    fn formulario_docente(&self, profesor: Option<&Profesor>) -> Formulario {
        Formulario::Docente {
            id: profesor.map(|p| p.id.clone()),
            nombre: profesor.map(|p| p.nombre.clone()).unwrap_or_default(),
            categoria: profesor.and_then(|p| CATEGORIAS.iter().position(|c| *c == p.categoria)).unwrap_or(0),
            departamento: profesor.and_then(|p| DEPARTAMENTOS.iter().position(|d| *d == p.departamento)).unwrap_or(0),
            correo: profesor.map(|p| p.correo.clone()).unwrap_or_default(),
            umbral: profesor.and_then(|p| p.umbral).map(|u| u.to_string()).unwrap_or_default(),
        }
    }

    pub(crate) fn aplicar_docente(&mut self, form: Formulario) {
        let Formulario::Docente { id, nombre, categoria, departamento, correo, umbral } = form else {
            return;
        };
        let nombre = nombre.trim().to_string();
        if nombre.is_empty() {
            self.nota("El docente necesita un nombre.");
            return;
        }
        let categoria = CATEGORIAS.get(categoria).copied().unwrap_or("Instructor").to_string();
        let departamento = DEPARTAMENTOS.get(departamento).copied().unwrap_or("Informática").to_string();
        let umbral = umbral.trim().parse::<u32>().ok().filter(|u| *u > 0);
        let editando = id.is_some();
        self.recuerdo(if editando { "Editar docente" } else { "Agregar docente" });
        match id {
            Some(id) => {
                if let Some(profesor) = self.horario.profesores.iter_mut().find(|p| p.id == id) {
                    profesor.nombre = nombre;
                    profesor.categoria = categoria;
                    profesor.departamento = departamento;
                    profesor.correo = correo.trim().to_string();
                    profesor.umbral = umbral;
                }
            }
            None => self.horario.profesores.push(Profesor {
                id: nuevo_id("p"),
                nombre,
                categoria,
                departamento,
                correo: correo.trim().to_string(),
                umbral,
                bloqueos: Vec::new(),
            }),
        }
        self.horario.tocar();
        self.guardar();
    }

    /* ------------------------------------------------------------------ */
    /* Subject-groups                                                      */
    /* ------------------------------------------------------------------ */

    fn formulario_asignatura(&self, asignatura: Option<&Asignatura>) -> Formulario {
        let profesor = asignatura
            .and_then(|a| a.profesor.as_deref())
            .and_then(|id| self.horario.profesores.iter().position(|p| p.id == id))
            .map_or(0, |i| i + 1);
        let local = asignatura
            .and_then(|a| a.local_preferido.as_deref())
            .and_then(|id| self.horario.locales.iter().position(|l| l.id == id))
            .map_or(0, |i| i + 1);
        Formulario::Asignatura {
            id: asignatura.map(|a| a.id.clone()),
            nombre: asignatura.map(|a| a.nombre.clone()).unwrap_or_default(),
            codigo: asignatura.map(|a| a.codigo.clone()).unwrap_or_default(),
            grupo: asignatura.and_then(|a| self.horario.grupos.iter().position(|g| g.id == a.grupo)).unwrap_or(0),
            profesor,
            encuentros: asignatura.map(|a| a.encuentros).unwrap_or(1).to_string(),
            horas: asignatura.map(|a| a.horas).unwrap_or(2).to_string(),
            tipo: asignatura.and_then(|a| TIPOS_ACTIVIDAD.iter().position(|t| *t == a.tipo)).unwrap_or(0),
            local,
            observaciones: asignatura.map(|a| a.observaciones.clone()).unwrap_or_default(),
        }
    }

    pub(crate) fn aplicar_asignatura(&mut self, form: Formulario) {
        let Formulario::Asignatura { id, nombre, codigo, grupo, profesor, encuentros, horas, tipo, local, observaciones } = form else {
            return;
        };
        let nombre = nombre.trim().to_string();
        let Some(grupo) = self.horario.grupos.get(grupo).map(|g| g.id.clone()) else {
            self.nota("Primero hace falta un grupo al que dar la asignatura.");
            return;
        };
        if nombre.is_empty() {
            self.nota("La asignatura necesita un nombre.");
            return;
        }
        let profesor = if profesor == 0 { None } else { self.horario.profesores.get(profesor - 1).map(|p| p.id.clone()) };
        let local = if local == 0 { None } else { self.horario.locales.get(local - 1).map(|l| l.id.clone()) };
        let tipo = TIPOS_ACTIVIDAD.get(tipo).copied().unwrap_or("Conferencia").to_string();
        let encuentros = encuentros.trim().parse::<u32>().ok().unwrap_or(1).clamp(1, 6);
        let horas = horas.trim().parse::<u32>().ok().unwrap_or(2).clamp(1, 8);
        let editando = id.is_some();
        self.recuerdo(if editando { "Editar asignatura" } else { "Agregar asignatura" });
        match id {
            Some(id) => {
                if let Some(asignatura) = self.horario.asignaturas.iter_mut().find(|a| a.id == id) {
                    asignatura.nombre = nombre;
                    asignatura.codigo = codigo.trim().to_string();
                    asignatura.grupo = grupo;
                    asignatura.profesor = profesor;
                    asignatura.encuentros = encuentros;
                    asignatura.horas = horas;
                    asignatura.tipo = tipo;
                    asignatura.local_preferido = local;
                    asignatura.observaciones = observaciones.trim().to_string();
                }
            }
            None => self.horario.asignaturas.push(Asignatura {
                id: nuevo_id("a"),
                nombre,
                codigo: codigo.trim().to_string(),
                grupo,
                profesor,
                encuentros,
                horas,
                tipo,
                local_preferido: local,
                observaciones: observaciones.trim().to_string(),
            }),
        }
        self.horario.tocar();
        self.guardar();
    }

    /* ------------------------------------------------------------------ */
    /* Lessons                                                             */
    /* ------------------------------------------------------------------ */

    fn formulario_leccion(&self, leccion: Option<&Leccion>, dia: usize, turno: usize) -> Formulario {
        let asignatura = leccion.and_then(|l| self.horario.asignaturas.iter().position(|a| a.id == l.asignatura)).unwrap_or(0);
        let local = leccion.and_then(|l| l.local.as_deref()).and_then(|id| self.horario.locales.iter().position(|l| l.id == id)).map_or(0, |i| i + 1);
        Formulario::Leccion {
            id: leccion.map(|l| l.id.clone()),
            asignatura,
            dia: leccion.map_or(dia, |l| usize::from(l.dia)),
            turno: leccion.and_then(|l| self.horario.turnos.iter().position(|t| t.id == l.turno)).unwrap_or(turno),
            local,
            nota: leccion.map(|l| l.nota.clone()).unwrap_or_default(),
        }
    }

    pub(crate) fn aplicar_leccion(&mut self, form: Formulario) {
        let Formulario::Leccion { id, asignatura, dia, turno, local, nota } = form else {
            return;
        };
        let Some(asignatura) = self.horario.asignaturas.get(asignatura).map(|a| a.id.clone()) else {
            self.nota("Primero hace falta una asignatura para poner en la rejilla.");
            return;
        };
        let Some(turno) = self.horario.turnos.get(turno).map(|t| t.id.clone()) else {
            return;
        };
        let dia = u8::try_from(dia.min(DIAS.len().saturating_sub(1))).unwrap_or(0);
        let local = if local == 0 { None } else { self.horario.locales.get(local - 1).map(|l| l.id.clone()) };
        let editando = id.is_some();
        self.recuerdo(if editando { "Editar lección" } else { "Agregar lección" });
        let leccion = Leccion { id: id.clone().unwrap_or_else(|| nuevo_id("e")), asignatura, dia, turno, local, nota: nota.trim().to_string() };
        let Some(version) = self.horario.activa_mut() else {
            self.nota("No hay una versión del horario que editar.");
            return;
        };
        match id.and_then(|id| version.lecciones.iter().position(|l| l.id == id)) {
            Some(indice) => {
                if let Some(slot) = version.lecciones.get_mut(indice) {
                    *slot = leccion;
                }
            }
            None => version.lecciones.push(leccion),
        }
        self.horario.tocar();
        self.guardar();
    }

    /// Moves one lesson to the free slot the analysis suggested, keeping the plan as it was so the
    /// move can be undone. Returns whether the lesson moved.
    pub(crate) fn mover_leccion(&mut self, sugerencia: &analisis::Sugerencia) -> bool {
        let valida =
            self.horario.turnos.iter().any(|t| t.id == sugerencia.turno) && self.horario.lecciones().iter().any(|l| l.id == sugerencia.leccion);
        if !valida {
            self.nota("La clase o la franja de la sugerencia ya no existen.");
            return false;
        }
        self.recuerdo("Mover una clase a una franja libre");
        let Some(version) = self.horario.activa_mut() else {
            self.nota("No hay una versión del horario que editar.");
            return false;
        };
        let Some(slot) = version.lecciones.iter_mut().find(|l| l.id == sugerencia.leccion) else {
            return false;
        };
        slot.dia = sugerencia.dia;
        slot.turno = sugerencia.turno.clone();
        self.horario.tocar();
        if self.guardar() {
            self.nota("Clase movida y guardada. Puedes deshacerlo con «Deshacer».");
        }
        true
    }

    /* ------------------------------------------------------------------ */
    /* Deletions                                                           */
    /* ------------------------------------------------------------------ */

    pub(crate) fn aplicar_borrado(&mut self, borrado: Borrado) {
        let etiqueta = match &borrado {
            Borrado::Docente(..) => "Eliminar docente",
            Borrado::Asignatura(..) => "Eliminar asignatura",
            Borrado::Leccion(..) => "Quitar una clase del horario",
            Borrado::Version(..) => "Eliminar versión",
        };
        let copia = self.horario.clone();
        match borrado {
            Borrado::Docente(id, _) => {
                self.horario.profesores.retain(|p| p.id != id);
                for asignatura in &mut self.horario.asignaturas {
                    if asignatura.profesor.as_deref() == Some(id.as_str()) {
                        asignatura.profesor = None;
                    }
                }
            }
            Borrado::Asignatura(id, _) => {
                self.horario.asignaturas.retain(|a| a.id != id);
                if let Some(version) = self.horario.activa_mut() {
                    version.lecciones.retain(|l| l.asignatura != id);
                }
            }
            Borrado::Leccion(id, _) => {
                if let Some(version) = self.horario.activa_mut() {
                    version.lecciones.retain(|l| l.id != id);
                }
            }
            Borrado::Version(id, _) => match self.horario.eliminar_version(&id) {
                Ok(()) => {}
                Err(e) => {
                    self.nota(e);
                    return;
                }
            },
        }
        self.historial.registrar(etiqueta, &copia);
        self.horario.tocar();
        if self.guardar() {
            self.nota(format!("Eliminado y guardado. Puedes deshacerlo con «Deshacer»: {etiqueta}."));
        }
    }

    /* ------------------------------------------------------------------ */
    /* Versions and exports                                                */
    /* ------------------------------------------------------------------ */

    pub(crate) fn guardar_version(&mut self, nombre: &str, nota: &str) {
        self.recuerdo("Guardar una versión nueva");
        self.horario.crear_version(nombre, nota);
        if self.guardar() {
            self.nota(format!("Versión guardada: {}", self.horario.activa().map(|v| v.nombre.clone()).unwrap_or_default()));
        }
    }

    /// Puts another saved version in front, keeping the one that was there.
    pub(crate) fn activar_version(&mut self, id: &str) {
        if self.horario.activa == id {
            return;
        }
        self.recuerdo("Activar otra versión");
        self.horario.activa = id.to_string();
        self.guardar();
    }

    /// Brings a saved version back as a new one.
    pub(crate) fn restaurar(&mut self, id: &str, nombre: &str) {
        let copia = self.horario.clone();
        let Some(nueva) = self.horario.restaurar_version(id) else {
            self.nota("La versión ya no existe.");
            return;
        };
        self.historial.registrar("Restaurar una versión", &copia);
        self.horario.activa = nueva;
        if self.guardar() {
            self.nota(format!("Restaurada «{nombre}» como versión nueva."));
        }
    }

    pub(crate) fn exportar_html(&mut self) {
        let texto = exportar::html(&self.horario, &self.filtro);
        let nombre = exportar::nombre_archivo(&self.horario, &self.filtro, "html");
        let ruta = self.ruta.parent().unwrap_or_else(|| std::path::Path::new(".")).join(nombre);
        match std::fs::write(&ruta, texto) {
            Ok(()) => {
                self.ultimo_html = Some(ruta.display().to_string());
                self.nota(format!("Horario en HTML escrito en {}", ruta.display()));
            }
            Err(e) => self.nota(format!("No se pudo escribir el HTML: {e}")),
        }
    }

    pub(crate) fn exportar_ics(&mut self) {
        let texto = exportar::ics(&self.horario, &self.filtro);
        let nombre = exportar::nombre_archivo(&self.horario, &self.filtro, "ics");
        let ruta = self.ruta.parent().unwrap_or_else(|| std::path::Path::new(".")).join(nombre);
        match std::fs::write(&ruta, texto) {
            Ok(()) => {
                self.ultimo_ics = Some(ruta.display().to_string());
                self.nota(format!("Calendario ICS escrito en {}", ruta.display()));
            }
            Err(e) => self.nota(format!("No se pudo escribir el ICS: {e}")),
        }
    }

    pub(crate) fn preparar_correo(&mut self) {
        let correo = exportar::correo(&self.horario, &self.filtro);
        let nombre = exportar::nombre_archivo(&self.horario, &self.filtro, "txt");
        let ruta = self.ruta.parent().unwrap_or_else(|| std::path::Path::new(".")).join(nombre);
        let texto = format!("Para: {}\nAsunto: {}\n\n{}", correo.destinatario, correo.asunto, correo.cuerpo);
        match std::fs::write(&ruta, texto) {
            Ok(()) => self.nota(format!("Borrador escrito en {}", ruta.display())),
            Err(e) => self.nota(format!("No se pudo escribir el borrador: {e}")),
        }
        self.ultimo_correo = Some(correo);
    }
}

/* ---------------------------------------------------------------------- */
/* Painting                                                                */
/* ---------------------------------------------------------------------- */

/// The whole screen, drawn where the module's content goes.
pub fn show(app: &mut MailApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    estilo(&ctx);
    // Ctrl+Z (Cmd+Z) undoes the last change, except while a form has the keyboard.
    let atajo = app.horario.form.is_none()
        && app.horario.borrar.is_none()
        && ctx.memory(|memoria| memoria.focused().is_none())
        && ui.input(|i| i.key_pressed(egui::Key::Z) && i.modifiers.command);
    if atajo {
        app.horario.deshacer();
    }
    ui.scope(|ui| {
        egui::Panel::right("horario_analisis").exact_size(400.0).resizable(true).frame(egui::Frame::NONE.fill(CREMA)).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| analisis(app, ui));
        });
        egui::Panel::top("horario_cabecera").frame(egui::Frame::NONE.fill(AZUL)).show(ui, |ui| cabecera(app, ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(CREMA)).show(ui, |ui| {
            aviso_danado(app, ui);
            if let Some(aviso) = app.horario.aviso.clone() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("· {aviso}")).size(16.0).color(VERDE_OSCURO));
                    if ui.button("Cerrar aviso").clicked() {
                        app.horario.aviso = None;
                    }
                });
                ui.separator();
            }
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| match app.horario.seccion {
                Seccion::Horario => rejilla(app, ui),
                Seccion::Docentes => docentes(app, ui),
                Seccion::Asignaturas => asignaturas(app, ui),
                Seccion::Versiones => versiones(app, ui),
                Seccion::Exportar => exportaciones(app, ui),
            });
        });
    });
    ventanas(app, &ctx);
}

/// Big text and big targets throughout: this is read by people in their sixties and seventies.
fn estilo(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Body, FontId::proportional(18.0));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(18.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(15.0));
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(26.0));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(15.0));
        style.spacing.item_spacing = egui::vec2(10.0, 9.0);
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        style.spacing.interact_size.y = 44.0;
    });
}

fn heading(ui: &mut Ui, texto: &str) {
    ui.label(RichText::new(texto).size(27.0).strong().color(AZUL));
}

fn grande(ui: &mut Ui, texto: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(texto).size(18.0)).min_size(egui::vec2(0.0, 48.0)))
}

fn verde(ui: &mut Ui, texto: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(texto).size(19.0).strong().color(AZUL)).fill(VERDE).min_size(egui::vec2(0.0, 50.0)))
}

fn cabecera(app: &mut MailApp, ui: &mut Ui) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(&app.horario.horario.universidad).size(19.0).color(VERDE).strong());
            ui.label(RichText::new("Generador de horarios docentes").size(32.0).color(Color32::WHITE).strong());
            ui.label(
                RichText::new(format!("{} · Curso {} · {}", app.horario.horario.facultad, app.horario.horario.curso, app.horario.horario.semestre))
                    .size(16.0)
                    .color(Color32::from_rgb(0xC6, 0xD2, 0xE8)),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(18.0);
            let version = app.horario.horario.activa().map(|v| v.nombre.clone()).unwrap_or_default();
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("Versión: {version}")).size(16.0).color(VERDE));
                let conflictos = analisis::conflictos(&app.horario.horario);
                let errores = conflictos.iter().filter(|c| c.es_error()).count();
                let color = if errores > 0 { Color32::from_rgb(0xFF, 0xC7, 0xBD) } else { Color32::WHITE };
                ui.label(RichText::new(format!("{errores} conflicto(s) · {} aviso(s)", conflictos.len() - errores)).size(16.0).color(color));
            });
        });
    });
    ui.add_space(8.0);
    let (linea, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
    ui.painter().rect_filled(linea, 0.0, VERDE);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        for seccion in Seccion::TODAS {
            let activa = app.horario.seccion == seccion;
            let (fondo, tinta) = if activa { (VERDE, AZUL) } else { (Color32::TRANSPARENT, Color32::WHITE) };
            let texto = RichText::new(seccion.nombre()).size(19.0).color(tinta).strong();
            if ui.add(egui::Button::new(texto).fill(fondo).min_size(egui::vec2(158.0, 48.0))).clicked() {
                app.horario.seccion = seccion;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(18.0);
            let disponible = app.horario.historial.puede_deshacer();
            let ultimo = app.horario.historial.etiqueta().map(|e| e.to_string());
            let tinta = if disponible { AZUL } else { Color32::from_rgb(0x8C, 0x97, 0xB4) };
            let fondo = if disponible { VERDE } else { Color32::from_rgb(0x3A, 0x47, 0x6E) };
            let boton = egui::Button::new(RichText::new("Deshacer").size(18.0).strong().color(tinta)).fill(fondo).min_size(egui::vec2(150.0, 48.0));
            let ayuda = match &ultimo {
                Some(etiqueta) => format!("Deshacer: {etiqueta} (Ctrl+Z)"),
                None => "No hay cambios que deshacer".to_string(),
            };
            if ui.add_enabled(disponible, boton).on_hover_text(RichText::new(ayuda).size(17.0)).clicked() {
                app.horario.deshacer();
            }
        });
    });
    ui.add_space(10.0);
}

/// The file on disk could not be read: the window says so and never writes over it until the owner
/// chooses between the previous save and a fresh plan.
fn aviso_danado(app: &mut MailApp, ui: &mut Ui) {
    let Some(mensaje) = app.horario.danado.clone() else { return };
    let respaldo = mailcraft_horario::modelo::ruta_respaldo(&app.horario.ruta);
    egui::Frame::NONE.fill(Color32::from_rgb(0xFF, 0xF1, 0xEF)).stroke(egui::Stroke::new(2.0, ROJO)).inner_margin(egui::Margin::same(12)).show(
        ui,
        |ui| {
            ui.label(RichText::new("El archivo del horario no se pudo leer").size(21.0).strong().color(ROJO));
            ui.label(
                RichText::new("Lo que se ve es el horario de ejemplo. No se escribirá nada encima del archivo hasta que elijas qué hacer con él.")
                    .size(17.0)
                    .color(TINTA),
            );
            ui.label(RichText::new(format!("Archivo: {}", app.horario.ruta.display())).size(15.0).color(TENUE));
            ui.label(RichText::new(format!("Copia de seguridad: {}", respaldo.display())).size(15.0).color(TENUE));
            ui.label(RichText::new(format!("Motivo: {mensaje}")).size(15.0).color(TENUE));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if grande(ui, "Usar la copia de seguridad").clicked() {
                    app.horario.usar_respaldo();
                }
                if grande(ui, "Empezar de cero (el archivo dañado se guarda aparte)").clicked() {
                    app.horario.apartar_danado();
                }
            });
        },
    );
    ui.separator();
}

/// The filter every section and every export works with.
fn selector_filtro(app: &mut MailApp, ui: &mut Ui) {
    let h = &app.horario.horario;
    let mut opciones: Vec<(String, Filtro)> = vec![("Todo el horario".to_string(), Filtro::Todo)];
    for profesor in &h.profesores {
        opciones.push((format!("Docente: {}", profesor.nombre), Filtro::Profesor(profesor.id.clone())));
    }
    for grupo in &h.grupos {
        opciones.push((format!("Grupo: {}", grupo.nombre), Filtro::Grupo(grupo.id.clone())));
    }
    let mut anos: Vec<u8> = h.grupos.iter().map(|g| g.ano).collect();
    anos.sort_unstable();
    anos.dedup();
    for ano in anos {
        opciones.push((format!("{ano}º año"), Filtro::Ano(ano)));
    }
    for asignatura in &h.asignaturas {
        opciones.push((format!("Asignatura: {}", asignatura.nombre), Filtro::Asignatura(asignatura.id.clone())));
    }
    for carrera in CARRERAS {
        if h.grupos.iter().any(|g| g.carrera == carrera) {
            opciones.push((format!("Carrera: {carrera}"), Filtro::Carrera((*carrera).to_string())));
        }
    }
    let actual = app.horario.horario.titulo(&app.horario.filtro);
    egui::ComboBox::from_id_salt("horario_filtro").width(360.0).selected_text(RichText::new(actual).size(17.0)).show_ui(ui, |ui| {
        for (texto, filtro) in opciones {
            ui.selectable_value(&mut app.horario.filtro, filtro, RichText::new(texto).size(17.0));
        }
    });
}

fn rejilla(app: &mut MailApp, ui: &mut Ui) {
    heading(ui, "Rejilla semanal");
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Ver:").size(17.0).color(TINTA));
        selector_filtro(app, ui);
        if verde(ui, "+ Nueva lección").clicked() {
            app.horario.form = Some(app.horario.formulario_leccion(None, 0, 0));
        }
        if grande(ui, "Generar el resto").clicked() {
            app.horario.propuesta = Some(analisis::generar(&app.horario.horario, false));
        }
        if grande(ui, "Rehacer todo").clicked() {
            app.horario.propuesta = Some(analisis::generar(&app.horario.horario, true));
        }
    });
    ui.add_space(6.0);
    let horario = &app.horario.horario;
    let lecciones = horario.filtrar(&app.horario.filtro);
    let conflictos = analisis::conflictos(horario);
    let mut en_conflicto: std::collections::HashSet<String> = std::collections::HashSet::new();
    for conflicto in conflictos.iter().filter(|c| c.es_error()) {
        for leccion in &conflicto.lecciones {
            en_conflicto.insert(leccion.clone());
        }
    }
    // What each cell shows, worked out before anything is drawn so the drawing may change the plan.
    let turnos: Vec<Turno> = horario.turnos.clone();
    let mut celdas: Vec<Vec<Vec<(Leccion, Etiqueta, bool)>>> = Vec::new();
    for turno in &turnos {
        let mut fila = Vec::new();
        for dia in 0..DIAS.len() {
            let dia = u8::try_from(dia).unwrap_or(0);
            let mut clases = Vec::new();
            for leccion in lecciones.iter().filter(|l| l.dia == dia && l.turno == turno.id) {
                let etiqueta = horario.etiqueta(leccion);
                let roja = en_conflicto.contains(&leccion.id);
                clases.push((leccion.clone(), etiqueta, roja));
            }
            fila.push(clases);
        }
        celdas.push(fila);
    }
    egui::Grid::new("horario_rejilla").num_columns(6).spacing([10.0, 10.0]).show(ui, |ui| {
        ui.label(RichText::new("Hora").size(17.0).strong().color(TENUE));
        for dia in DIAS {
            ui.label(RichText::new(dia).size(18.0).strong().color(AZUL));
        }
        ui.end_row();
        for (indice, turno) in turnos.iter().enumerate() {
            ui.vertical(|ui| {
                ui.label(RichText::new(&turno.inicio).size(18.0).strong().color(AZUL));
                ui.label(RichText::new(&turno.fin).size(15.0).color(TENUE));
                ui.label(RichText::new(format!("{} h", turno.horas)).size(14.0).color(TENUE));
            });
            let fila = celdas.get(indice).cloned().unwrap_or_default();
            for (dia, clases) in fila.into_iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_min_width(156.0);
                    for (leccion, etiqueta, roja) in &clases {
                        tarjeta(app, ui, leccion, etiqueta, *roja);
                    }
                    let nuevo = ui.add(
                        egui::Button::new(RichText::new("+ añadir").size(15.0).color(TENUE))
                            .fill(Color32::from_rgb(0xEC, 0xF0, 0xE4))
                            .min_size(egui::vec2(120.0, 44.0)),
                    );
                    if nuevo.clicked() {
                        app.horario.form = Some(app.horario.formulario_leccion(None, dia, indice));
                    }
                });
            }
            ui.end_row();
        }
    });
}

fn tarjeta(app: &mut MailApp, ui: &mut Ui, leccion: &Leccion, etiqueta: &Etiqueta, roja: bool) {
    let borde = if roja { egui::Stroke::new(2.5, ROJO) } else { egui::Stroke::new(1.0, BORDE) };
    egui::Frame::NONE
        .fill(if roja { Color32::from_rgb(0xFF, 0xF1, 0xEF) } else { Color32::WHITE })
        .stroke(borde)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(140.0);
            if roja {
                ui.label(RichText::new("⚠ Conflicto").size(14.0).strong().color(ROJO));
            }
            ui.label(RichText::new(&etiqueta.asignatura).size(17.0).strong().color(TINTA));
            ui.label(RichText::new(format!("{} · {}", etiqueta.grupo, etiqueta.tipo)).size(14.0).color(TENUE));
            ui.label(RichText::new(format!("{} · {}", etiqueta.profesor, etiqueta.local)).size(14.0).color(TENUE));
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(RichText::new("Editar").size(15.0)).min_size(egui::vec2(0.0, 44.0))).clicked() {
                    let dia = usize::from(leccion.dia);
                    let turno = app.horario.horario.turnos.iter().position(|t| t.id == leccion.turno).unwrap_or(0);
                    let form = app.horario.formulario_leccion(Some(leccion), dia, turno);
                    app.horario.form = Some(form);
                }
                if ui.add(egui::Button::new(RichText::new("Quitar").size(15.0).color(ROJO)).min_size(egui::vec2(0.0, 44.0))).clicked() {
                    app.horario.borrar = Some(Borrado::Leccion(leccion.id.clone(), etiqueta.asignatura.clone()));
                }
            });
        });
}

fn analisis(app: &mut MailApp, ui: &mut Ui) {
    ui.add_space(8.0);
    heading(ui, "Conflictos y carga");
    let horario = &app.horario.horario;
    let conflictos = analisis::conflictos(horario);
    let indicadores = analisis::indicadores(horario);
    ui.label(
        RichText::new(format!(
            "{} clases · {} h por semana · cobertura {} % · {} semanas",
            indicadores.lecciones, indicadores.horas_semana, indicadores.cobertura, indicadores.semanas
        ))
        .size(16.0)
        .color(TINTA),
    );
    ui.label(
        RichText::new(format!(
            "{} docentes · {} en sobrecarga ({} h de más)",
            indicadores.profesores, indicadores.docentes_sobrecarga, indicadores.sobrecarga_total
        ))
        .size(16.0)
        .color(if indicadores.docentes_sobrecarga > 0 { ROJO } else { TINTA }),
    );
    ui.separator();
    ui.label(RichText::new(format!("Conflictos y avisos ({})", conflictos.len())).size(19.0).strong().color(AZUL));
    egui::ScrollArea::vertical().id_salt("horario_conflictos").max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
        if conflictos.is_empty() {
            ui.label(RichText::new("Ninguno: el horario está limpio.").size(16.0).color(VERDE_OSCURO));
        }
        // Teacher, group and room clashes usually name the same move: it is offered once.
        let mut ofrecidas: std::collections::HashSet<(String, u8, String)> = std::collections::HashSet::new();
        for conflicto in &conflictos {
            let color = if conflicto.es_error() { ROJO } else { AMBAR };
            ui.label(
                RichText::new(format!("{} · {}", if conflicto.es_error() { "Problema" } else { "Aviso" }, conflicto.titulo))
                    .size(16.0)
                    .strong()
                    .color(color),
            );
            ui.label(RichText::new(&conflicto.detalle).size(15.0).color(TINTA));
            if let Some(sugerencia) = conflicto.sugerencia.clone() {
                let clave = (sugerencia.leccion.clone(), sugerencia.dia, sugerencia.turno.clone());
                if ofrecidas.insert(clave)
                    && ui.add(egui::Button::new(RichText::new(&sugerencia.texto).size(16.0)).min_size(egui::vec2(0.0, 44.0))).clicked()
                {
                    app.horario.mover_leccion(&sugerencia);
                }
            }
            ui.add_space(4.0);
        }
    });
    ui.separator();
    ui.label(RichText::new("Carga docente").size(19.0).strong().color(AZUL));
    maximo_semanal(app, ui);
    // Read after the maximum may have changed: the summary is never a frame behind the control.
    let carga = analisis::carga(&app.horario.horario);
    if carga.en_sobrecarga == 0 {
        ui.label(RichText::new("Ningún docente pasa del máximo.").size(16.0).color(VERDE_OSCURO));
    } else {
        ui.label(
            RichText::new(format!(
                "Pasan del máximo: {} de {} docentes ({} h de más por semana).",
                carga.en_sobrecarga,
                carga.filas.len(),
                carga.sobrecarga_total
            ))
            .size(16.0)
            .strong()
            .color(ROJO),
        );
    }
    carga_tabla(ui, &carga);
}

/// The weekly ceiling every teacher is measured against, changed from the summary itself: the two
/// large buttons step two hours, which is one meeting in this faculty's timetable.
fn maximo_semanal(app: &mut MailApp, ui: &mut Ui) {
    let actual = app.horario.horario.umbral_semanal;
    let mut nuevo = actual;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Máximo semanal").size(17.0).strong().color(TINTA));
        if ui.add(egui::Button::new(RichText::new("−").size(20.0)).min_size(egui::vec2(48.0, 44.0))).clicked() {
            nuevo = actual.saturating_sub(2).max(1);
        }
        ui.label(RichText::new(format!("{nuevo} h")).size(19.0).strong().color(AZUL));
        if ui.add(egui::Button::new(RichText::new("+").size(20.0)).min_size(egui::vec2(48.0, 44.0))).clicked() {
            nuevo = (actual + 2).min(60);
        }
    });
    if nuevo != actual {
        app.horario.horario.umbral_semanal = nuevo;
        app.horario.guardar();
    }
}

/// One teacher per row, wrapped: a narrow panel must not push the last column off the window.
fn carga_tabla(ui: &mut Ui, carga: &Carga) {
    for fila in &carga.filas {
        let FilaCarga { nombre, horas, umbral, sobrecarga, estado, .. } = fila;
        let color = if *sobrecarga > 0 { ROJO } else { TINTA };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(nombre).size(16.0).strong().color(color));
            ui.label(RichText::new(format!("{horas} h de {umbral} h")).size(15.0).color(TENUE));
            let texto = match estado {
                EstadoCarga::Sobrecarga => format!("sobrecarga +{sobrecarga} h"),
                EstadoCarga::Limite => "en el máximo".to_string(),
                EstadoCarga::Normal => "en orden".to_string(),
            };
            ui.label(RichText::new(texto).size(15.0).strong().color(color));
        });
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!("Total {} h · promedio {:.1} h · desviación media {:.1} h", carga.total_horas, carga.promedio, carga.desviacion_media))
            .size(15.0)
            .color(TENUE),
    );
}

fn docentes(app: &mut MailApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        heading(ui, "Docentes");
        if verde(ui, "+ Agregar docente").clicked() {
            let form = app.horario.formulario_docente(None);
            app.horario.form = Some(form);
        }
    });
    ui.label(RichText::new("Los datos se guardan solos en el archivo del horario.").size(15.0).color(TENUE));
    ui.separator();
    let profesores = app.horario.horario.profesores.clone();
    let carga = analisis::carga(&app.horario.horario);
    for profesor in profesores {
        let horas = carga.filas.iter().find(|f| f.id == profesor.id);
        egui::Frame::NONE.fill(Color32::WHITE).stroke(egui::Stroke::new(1.0, BORDE)).corner_radius(8.0).inner_margin(egui::Margin::same(10)).show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&profesor.nombre).size(19.0).strong().color(TINTA));
                        ui.label(
                            RichText::new(format!("{} · {} · {}", profesor.categoria, profesor.departamento, profesor.correo))
                                .size(15.0)
                                .color(TENUE),
                        );
                        let umbral = profesor.umbral.map_or_else(|| "general".to_string(), |u| format!("{u} h"));
                        let horas = horas.map_or(0, |f| f.horas);
                        let sobre = horas > profesor.umbral.unwrap_or(app.horario.horario.umbral_semanal);
                        ui.label(RichText::new(format!("{horas} h por semana · umbral {umbral}")).size(15.0).color(if sobre { ROJO } else { TENUE }));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Eliminar").size(16.0).color(ROJO)).min_size(egui::vec2(110.0, 44.0))).clicked() {
                            app.horario.borrar = Some(Borrado::Docente(profesor.id.clone(), profesor.nombre.clone()));
                        }
                        if ui.add(egui::Button::new(RichText::new("Editar").size(16.0)).min_size(egui::vec2(110.0, 44.0))).clicked() {
                            let form = app.horario.formulario_docente(Some(&profesor));
                            app.horario.form = Some(form);
                        }
                    });
                });
            },
        );
    }
}

fn asignaturas(app: &mut MailApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        heading(ui, "Asignaturas por grupo");
        if verde(ui, "+ Agregar asignatura").clicked() {
            let form = app.horario.formulario_asignatura(None);
            app.horario.form = Some(form);
        }
    });
    ui.separator();
    let asignaturas = app.horario.horario.asignaturas.clone();
    for asignatura in asignaturas {
        let grupo = app.horario.horario.grupo(&asignatura.grupo).map(|g| g.nombre.clone()).unwrap_or_else(|| "Sin grupo".into());
        let docente = asignatura
            .profesor
            .as_deref()
            .and_then(|id| app.horario.horario.profesor(id))
            .map(|p| p.nombre.clone())
            .unwrap_or_else(|| "Sin docente".into());
        egui::Frame::NONE.fill(Color32::WHITE).stroke(egui::Stroke::new(1.0, BORDE)).corner_radius(8.0).inner_margin(egui::Margin::same(10)).show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{} · {}", asignatura.nombre, grupo)).size(19.0).strong().color(TINTA));
                        ui.label(
                            RichText::new(format!(
                                "{} · {} · {} encuentro(s) de {} h · {}",
                                asignatura.codigo, docente, asignatura.encuentros, asignatura.horas, asignatura.tipo
                            ))
                            .size(15.0)
                            .color(TENUE),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Eliminar").size(16.0).color(ROJO)).min_size(egui::vec2(110.0, 44.0))).clicked() {
                            app.horario.borrar = Some(Borrado::Asignatura(asignatura.id.clone(), asignatura.nombre.clone()));
                        }
                        if ui.add(egui::Button::new(RichText::new("Editar").size(16.0)).min_size(egui::vec2(110.0, 44.0))).clicked() {
                            let form = app.horario.formulario_asignatura(Some(&asignatura));
                            app.horario.form = Some(form);
                        }
                    });
                });
            },
        );
    }
}

fn versiones(app: &mut MailApp, ui: &mut Ui) {
    heading(ui, "Versiones del horario");
    ui.label(
        RichText::new("Guardar una versión copia el horario tal como está ahora; restaurar trae una copia como versión nueva.")
            .size(16.0)
            .color(TENUE),
    );
    ui.label(
        RichText::new(format!(
            "Cada guardado deja el archivo anterior como copia de seguridad: {}",
            mailcraft_horario::modelo::ruta_respaldo(&app.horario.ruta).display()
        ))
        .size(15.0)
        .color(TENUE),
    );
    ui.horizontal(|ui| {
        if verde(ui, "+ Guardar versión actual").clicked() {
            app.horario.form = Some(Formulario::Version { nombre: String::new(), nota: String::new() });
        }
    });
    ui.separator();
    let versiones = app.horario.horario.versiones.clone();
    let activa = app.horario.horario.activa.clone();
    for version in versiones {
        let es_activa = version.id == activa;
        egui::Frame::NONE
            .fill(if es_activa { Color32::from_rgb(0xF1, 0xF8, 0xDC) } else { Color32::WHITE })
            .stroke(egui::Stroke::new(if es_activa { 2.0 } else { 1.0 }, if es_activa { VERDE } else { BORDE }))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&version.nombre).size(19.0).strong().color(TINTA));
                        ui.label(
                            RichText::new(format!(
                                "{} clases · creada {} · modificada {}",
                                version.lecciones.len(),
                                version.creada,
                                version.modificada
                            ))
                            .size(15.0)
                            .color(TENUE),
                        );
                        if !version.nota.is_empty() {
                            ui.label(RichText::new(&version.nota).size(15.0).color(TINTA));
                        }
                        if es_activa {
                            ui.label(RichText::new("Versión activa").size(15.0).strong().color(VERDE_OSCURO));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Eliminar").size(16.0).color(ROJO)).min_size(egui::vec2(100.0, 44.0))).clicked() {
                            app.horario.borrar = Some(Borrado::Version(version.id.clone(), version.nombre.clone()));
                        }
                        if ui.add(egui::Button::new(RichText::new("Restaurar").size(16.0)).min_size(egui::vec2(110.0, 44.0))).clicked() {
                            app.horario.restaurar(&version.id, &version.nombre);
                        }
                        if !es_activa && ui.add(egui::Button::new(RichText::new("Activar").size(16.0)).min_size(egui::vec2(100.0, 44.0))).clicked() {
                            app.horario.activar_version(&version.id);
                        }
                    });
                });
            });
    }
}

fn exportaciones(app: &mut MailApp, ui: &mut Ui) {
    heading(ui, "Exportar");
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Qué se exporta:").size(17.0));
        selector_filtro(app, ui);
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if verde(ui, "Exportar a HTML").clicked() {
            app.horario.exportar_html();
        }
        if grande(ui, "Exportar a ICS").clicked() {
            app.horario.exportar_ics();
        }
        if grande(ui, "Borrador para el correo del centro").clicked() {
            app.horario.preparar_correo();
        }
    });
    ui.separator();
    if let Some(ruta) = &app.horario.ultimo_html {
        ui.label(RichText::new(format!("HTML: {ruta}")).size(16.0).color(VERDE_OSCURO));
    }
    if let Some(ruta) = &app.horario.ultimo_ics {
        ui.label(RichText::new(format!("ICS: {ruta}")).size(16.0).color(VERDE_OSCURO));
    }
    if let Some(correo) = app.horario.ultimo_correo.clone() {
        ui.add_space(4.0);
        ui.label(RichText::new(format!("Para: {}", if correo.destinatario.is_empty() { "(el centro)" } else { &correo.destinatario })).size(16.0));
        ui.label(RichText::new(format!("Asunto: {}", correo.asunto)).size(16.0).strong().color(AZUL));
        let mut cuerpo = correo.cuerpo.clone();
        ui.add(egui::TextEdit::multiline(&mut cuerpo).desired_rows(12).desired_width(f32::INFINITY).interactive(false));
        ui.label(RichText::new(exportar::enlace_mailto(&correo)).size(13.0).color(TENUE));
    }
}

/* ---------------------------------------------------------------------- */
/* The forms and the confirmations                                         */
/* ---------------------------------------------------------------------- */

fn ventanas(app: &mut MailApp, ctx: &egui::Context) {
    formulario(app, ctx);
    confirmacion(app, ctx);
    propuesta(app, ctx);
}

fn window(_ctx: &egui::Context, titulo: &str) -> egui::Window<'static> {
    egui::Window::new(RichText::new(titulo).size(22.0).strong().color(AZUL))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .min_width(620.0)
}

fn campo(ui: &mut Ui, etiqueta: &str, valor: &mut String) {
    ui.label(RichText::new(etiqueta).size(17.0).strong().color(TINTA));
    ui.add(egui::TextEdit::singleline(valor).desired_width(f32::INFINITY).font(TextStyle::Body));
    ui.add_space(4.0);
}

fn formulario(app: &mut MailApp, ctx: &egui::Context) {
    let Some(form) = app.horario.form.clone() else { return };
    let mut guardar = false;
    let mut cancelar = false;
    let titulo = match &form {
        Formulario::Docente { id, .. } => {
            if id.is_some() {
                "Editar docente"
            } else {
                "Agregar docente"
            }
        }
        Formulario::Asignatura { id, .. } => {
            if id.is_some() {
                "Editar asignatura"
            } else {
                "Agregar asignatura"
            }
        }
        Formulario::Leccion { id, .. } => {
            if id.is_some() {
                "Editar lección"
            } else {
                "Agregar lección"
            }
        }
        Formulario::Version { .. } => "Guardar una versión",
    };
    let mut abierto = form;
    window(ctx, titulo).show(ctx, |ui| {
        match &mut abierto {
            Formulario::Docente { nombre, categoria, departamento, correo, umbral, .. } => {
                campo(ui, "Nombre y apellidos", nombre);
                ui.label(RichText::new("Categoría docente").size(17.0).strong());
                egui::ComboBox::from_id_salt("docente_categoria")
                    .width(ui.available_width())
                    .selected_text(RichText::new(CATEGORIAS.get(*categoria).copied().unwrap_or("Instructor")).size(17.0))
                    .show_ui(ui, |ui| {
                        for (indice, valor) in CATEGORIAS.iter().enumerate() {
                            ui.selectable_value(categoria, indice, RichText::new(*valor).size(17.0));
                        }
                    });
                ui.label(RichText::new("Departamento").size(17.0).strong());
                egui::ComboBox::from_id_salt("docente_departamento")
                    .width(ui.available_width())
                    .selected_text(RichText::new(DEPARTAMENTOS.get(*departamento).copied().unwrap_or("Informática")).size(17.0))
                    .show_ui(ui, |ui| {
                        for (indice, valor) in DEPARTAMENTOS.iter().enumerate() {
                            ui.selectable_value(departamento, indice, RichText::new(*valor).size(17.0));
                        }
                    });
                campo(ui, "Correo electrónico", correo);
                campo(ui, "Umbral semanal de horas (vacío: el general)", umbral);
            }
            Formulario::Asignatura { nombre, codigo, grupo, profesor, encuentros, horas, tipo, local, observaciones, .. } => {
                campo(ui, "Nombre de la asignatura", nombre);
                campo(ui, "Código", codigo);
                ui.label(RichText::new("Grupo").size(17.0).strong());
                let grupos: Vec<String> = app.horario.horario.grupos.iter().map(|g| g.nombre.clone()).collect();
                let actual = grupos.get(*grupo).cloned().unwrap_or_else(|| "Sin grupo".into());
                egui::ComboBox::from_id_salt("asignatura_grupo").width(ui.available_width()).selected_text(RichText::new(actual).size(17.0)).show_ui(
                    ui,
                    |ui| {
                        for (indice, valor) in grupos.iter().enumerate() {
                            ui.selectable_value(grupo, indice, RichText::new(valor).size(17.0));
                        }
                    },
                );
                ui.label(RichText::new("Docente").size(17.0).strong());
                let mut docentes = vec!["Sin docente".to_string()];
                docentes.extend(app.horario.horario.profesores.iter().map(|p| p.nombre.clone()));
                let actual = docentes.get(*profesor).cloned().unwrap_or_else(|| "Sin docente".into());
                egui::ComboBox::from_id_salt("asignatura_docente")
                    .width(ui.available_width())
                    .selected_text(RichText::new(actual).size(17.0))
                    .show_ui(ui, |ui| {
                        for (indice, valor) in docentes.iter().enumerate() {
                            ui.selectable_value(profesor, indice, RichText::new(valor).size(17.0));
                        }
                    });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        campo(ui, "Encuentros por semana", encuentros);
                    });
                    ui.vertical(|ui| {
                        campo(ui, "Horas por encuentro", horas);
                    });
                });
                ui.label(RichText::new("Tipo de actividad").size(17.0).strong());
                egui::ComboBox::from_id_salt("asignatura_tipo")
                    .width(ui.available_width())
                    .selected_text(RichText::new(TIPOS_ACTIVIDAD.get(*tipo).copied().unwrap_or("Conferencia")).size(17.0))
                    .show_ui(ui, |ui| {
                        for (indice, valor) in TIPOS_ACTIVIDAD.iter().enumerate() {
                            ui.selectable_value(tipo, indice, RichText::new(*valor).size(17.0));
                        }
                    });
                ui.label(RichText::new("Local preferido").size(17.0).strong());
                let mut locales = vec!["Sin preferencia".to_string()];
                locales.extend(app.horario.horario.locales.iter().map(|l| format!("{} ({} plazas)", l.nombre, l.capacidad)));
                let actual = locales.get(*local).cloned().unwrap_or_else(|| "Sin preferencia".into());
                egui::ComboBox::from_id_salt("asignatura_local").width(ui.available_width()).selected_text(RichText::new(actual).size(17.0)).show_ui(
                    ui,
                    |ui| {
                        for (indice, valor) in locales.iter().enumerate() {
                            ui.selectable_value(local, indice, RichText::new(valor).size(17.0));
                        }
                    },
                );
                ui.label(RichText::new("Observaciones").size(17.0).strong());
                ui.add(egui::TextEdit::multiline(observaciones).desired_rows(3).desired_width(f32::INFINITY));
            }
            Formulario::Leccion { asignatura, dia, turno, local, nota, .. } => {
                ui.label(RichText::new("Asignatura").size(17.0).strong());
                let nombres: Vec<String> = app.horario.horario.asignaturas.iter().map(|a| a.nombre.clone()).collect();
                let actual = nombres.get(*asignatura).cloned().unwrap_or_else(|| "Sin asignatura".into());
                egui::ComboBox::from_id_salt("leccion_asignatura")
                    .width(ui.available_width())
                    .selected_text(RichText::new(actual).size(17.0))
                    .show_ui(ui, |ui| {
                        for (indice, valor) in nombres.iter().enumerate() {
                            ui.selectable_value(asignatura, indice, RichText::new(valor).size(17.0));
                        }
                    });
                ui.label(RichText::new("Día").size(17.0).strong());
                let actual = DIAS.get(*dia).copied().unwrap_or("Lunes");
                egui::ComboBox::from_id_salt("leccion_dia").width(ui.available_width()).selected_text(RichText::new(actual).size(17.0)).show_ui(
                    ui,
                    |ui| {
                        for (indice, valor) in DIAS.iter().enumerate() {
                            ui.selectable_value(dia, indice, RichText::new(*valor).size(17.0));
                        }
                    },
                );
                ui.label(RichText::new("Franja").size(17.0).strong());
                let franjas: Vec<String> = app.horario.horario.turnos.iter().map(|t| format!("{} – {}", t.inicio, t.fin)).collect();
                let actual = franjas.get(*turno).cloned().unwrap_or_else(|| "Sin franja".into());
                egui::ComboBox::from_id_salt("leccion_turno").width(ui.available_width()).selected_text(RichText::new(actual).size(17.0)).show_ui(
                    ui,
                    |ui| {
                        for (indice, valor) in franjas.iter().enumerate() {
                            ui.selectable_value(turno, indice, RichText::new(valor).size(17.0));
                        }
                    },
                );
                ui.label(RichText::new("Local").size(17.0).strong());
                let mut locales = vec!["Sin local".to_string()];
                locales.extend(app.horario.horario.locales.iter().map(|l| l.nombre.clone()));
                let actual = locales.get(*local).cloned().unwrap_or_else(|| "Sin local".into());
                egui::ComboBox::from_id_salt("leccion_local").width(ui.available_width()).selected_text(RichText::new(actual).size(17.0)).show_ui(
                    ui,
                    |ui| {
                        for (indice, valor) in locales.iter().enumerate() {
                            ui.selectable_value(local, indice, RichText::new(valor).size(17.0));
                        }
                    },
                );
                campo(ui, "Nota para el docente", nota);
            }
            Formulario::Version { nombre, nota } => {
                campo(ui, "Nombre de la versión (vacío: la fecha de hoy)", nombre);
                campo(ui, "Nota (qué cambió)", nota);
            }
        }
        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            if verde(ui, "Guardar").clicked() {
                guardar = true;
            }
            if grande(ui, "Cancelar").clicked() {
                cancelar = true;
            }
        });
    });
    if guardar {
        match abierto.clone() {
            Formulario::Docente { .. } => app.horario.aplicar_docente(abierto),
            Formulario::Asignatura { .. } => app.horario.aplicar_asignatura(abierto),
            Formulario::Leccion { .. } => app.horario.aplicar_leccion(abierto),
            Formulario::Version { nombre, nota } => app.horario.guardar_version(&nombre, &nota),
        }
        app.horario.form = None;
    } else if cancelar {
        app.horario.form = None;
    } else {
        app.horario.form = Some(abierto);
    }
}

fn confirmacion(app: &mut MailApp, ctx: &egui::Context) {
    let Some(borrado) = app.horario.borrar.clone() else { return };
    let (texto, que) = match &borrado {
        Borrado::Docente(_, nombre) => (format!("¿Eliminar al docente «{nombre}»? Sus asignaturas quedarán sin docente."), "Eliminar docente"),
        Borrado::Asignatura(_, nombre) => (format!("¿Eliminar la asignatura «{nombre}» y sus clases del horario?"), "Eliminar asignatura"),
        Borrado::Leccion(_, nombre) => (format!("¿Quitar del horario la clase de «{nombre}»?"), "Quitar la clase"),
        Borrado::Version(_, nombre) => (format!("¿Eliminar la versión «{nombre}»? Podrás deshacerlo desde el botón Deshacer."), "Eliminar versión"),
    };
    let mut si = false;
    let mut no = false;
    window(ctx, "Confirmar").show(ctx, |ui| {
        ui.label(RichText::new(texto).size(18.0).color(TINTA));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new(que).size(18.0).color(Color32::WHITE)).fill(ROJO).min_size(egui::vec2(220.0, 50.0))).clicked() {
                si = true;
            }
            if grande(ui, "Cancelar").clicked() {
                no = true;
            }
        });
    });
    if si {
        app.horario.aplicar_borrado(borrado);
        app.horario.borrar = None;
    } else if no {
        app.horario.borrar = None;
    }
}

fn propuesta(app: &mut MailApp, ctx: &egui::Context) {
    let Some(propuesta) = app.horario.propuesta.clone() else { return };
    let mut aplicar = false;
    let mut descartar = false;
    window(ctx, "Propuesta de horario").show(ctx, |ui| {
        ui.label(
            RichText::new(format!("Colocaría {} clase(s), {} h nuevas.", propuesta.colocadas, propuesta.horas_nuevas))
                .size(19.0)
                .strong()
                .color(TINTA),
        );
        ui.label(
            RichText::new(format!("Ya colocadas que se conservan: {}.", propuesta.lecciones.len().saturating_sub(propuesta.colocadas)))
                .size(16.0)
                .color(TENUE),
        );
        if !propuesta.no_colocadas.is_empty() {
            ui.separator();
            ui.label(RichText::new("No se pudieron colocar:").size(17.0).strong().color(AMBAR));
            for falta in &propuesta.no_colocadas {
                ui.label(
                    RichText::new(format!("· {} ({}) — faltan {} · {}", falta.asignatura, falta.grupo, falta.faltan, falta.motivo))
                        .size(15.0)
                        .color(TINTA),
                );
            }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if verde(ui, "Aplicar la propuesta").clicked() {
                aplicar = true;
            }
            if grande(ui, "Descartar").clicked() {
                descartar = true;
            }
        });
    });
    if aplicar {
        app.horario.recuerdo("Aplicar la propuesta del generador");
        if let Some(version) = app.horario.horario.activa_mut() {
            version.lecciones = propuesta.lecciones.clone();
        }
        app.horario.horario.tocar();
        app.horario.guardar();
        app.horario.propuesta = None;
        app.horario.nota(format!("Propuesta aplicada: {} clase(s) colocadas.", propuesta.colocadas));
    } else if descartar {
        app.horario.propuesta = None;
    }
}

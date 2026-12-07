// SPDX-FileCopyrightText: MailCraft contributors
// SPDX-License-Identifier: MIT OR Apache-2.0
//! Horario docente de la Universidad de Holguín (Maestría MAIPA).
//!
//! Este crate es el núcleo del generador de horarios de la Facultad de Informática y Matemática:
//! el modelo de datos ([`modelo`]), la detección de conflictos y el cálculo de la carga docente
//! ([`analisis`]) y la publicación del horario ([`exportar`]) como página HTML visual y como
//! calendario iCalendar.
//!
//! Todo es texto y datos del centro: no hay red ni cuentas. El horario se guarda en un archivo
//! JSON que el propio programa lee y escribe, y las versiones que se guardan son copias completas
//! de ese horario, con nombre, nota y fecha.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod analisis;
pub mod exportar;
pub mod modelo;

#[cfg(test)]
mod analisis_tests;
#[cfg(test)]
mod exportar_tests;
#[cfg(test)]
mod modelo_tests;

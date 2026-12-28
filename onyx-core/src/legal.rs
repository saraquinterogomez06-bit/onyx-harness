use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

pub const FREE_EULA_TEXT: &str = r#"Licencia gratuita de OnyxHarness

El titular te concede una licencia gratuita, no exclusiva e intransferible para instalar y utilizar la edición Free en equipos bajo tu control. Puedes utilizarla con fines personales y comerciales, tanto en proyectos propios como en encargos para clientes. Puedes cobrar por tu trabajo y entregar los resultados de tus proyectos.

Se prohíbe vender, revender, alquilar, sublicenciar o redistribuir el programa o sus copias. Se prohíbe ofrecer acceso de pago a sus funciones, incluso mediante una interfaz propia, un servicio SaaS, una API, un paquete comercial o un servicio intermediario que envuelva el software.

El titular conserva los derechos sobre el programa. Las dependencias y las API externas se rigen por sus propias condiciones. Tú eliges los proveedores y asumes los costes de sus servicios. Conserva tus credenciales en privado y revisa los resultados antes de usarlos.

Esta licencia cubre la edición gratuita. El módulo Pro requiere autorización independiente. En caso de incumplimiento cesa el permiso de uso. Debes retirar las copias del programa. Se respetan los derechos irrenunciables previstos por la ley aplicable."#;

pub const PRO_NDA_TEXT: &str = r#"Acuerdo de confidencialidad de OnyxHarness Pro

1. Objeto y alcance. Al aceptar, te obligas frente al titular de OnyxHarness a custodiar pro.bundle y a utilizarlo únicamente en instalaciones autorizadas por tu licencia de compra. La compra en Ko-fi o Gumroad te permite acceder al módulo según esa licencia. El titular conserva la propiedad intelectual.

2. Información confidencial. Comprende el paquete completo o parcial, código fuente o compilado, módulos WASM, prompts internos, instrucciones del sistema, reglas de decisión, plantillas, parámetros, claves internas, documentación privada y cualquier copia, volcado, captura, transcripción o derivado que revele estos elementos.

3. Uso limitado. Solo puedes usar esta información para operar el módulo en OnyxHarness. Quedan prohibidos la ingeniería inversa, el desensamblado, la descompilación de WASM, el descifrado o la reconstrucción del código, la modificación del módulo y la elusión de sus controles, salvo derechos irrenunciables previstos por la ley.

4. Prompts y análisis. Se prohíbe extraer, inducir la revelación de, registrar, reconstruir o publicar prompts internos o instrucciones ocultas mediante consultas, depuración, inspección de memoria, interceptación de comunicaciones o cualquier otro procedimiento. Se prohíbe utilizar material confidencial para entrenar modelos o replicar el módulo.

5. Custodia. Protege los archivos y credenciales con controles de acceso adecuados. Se prohíbe prestar, compartir, transferir, vender o sublicenciar el módulo y subirlo a repositorios públicos o privados, servicios de sincronización, foros, sistemas de incidencias o servicios externos de análisis. Excluye el paquete y los datos confidenciales de commits, registros y copias compartidas.

6. Incidentes. Si detectas acceso indebido, pérdida o divulgación, limita el acceso, evita nuevas copias y avisa sin demora al titular por el canal de compra. Coopera para retirar el material expuesto y remediar el incidente.

7. Exclusiones. Queda excluida la información que puedas acreditar como pública sin incumplimiento, conocida legítimamente con anterioridad, recibida lícitamente sin deber de secreto o desarrollada de forma independiente. Ante una orden legal vinculante, comunica solo lo imprescindible y avisa previamente al titular si la ley lo permite.

8. Vigencia. El deber de reserva comienza al aceptar y subsiste mientras la información conserve su carácter confidencial, incluso tras dejar de usar Pro. Al finalizar la autorización, cesa el uso y elimina las copias bajo tu control, salvo conservación exigida por ley, que seguirá sujeta a reserva.

9. Incumplimiento. El titular podrá retirar la autorización y ejercer las acciones previstas en la legislación aplicable. Se mantienen los derechos imperativos de ambas partes. Al escribir la frase de aceptación confirmas que has leído el acuerdo y te comprometes a cumplirlo."#;

pub const PHRASE: &str = "ACEPTO EL NDA";

#[derive(Serialize, Deserialize)]
struct Acceptance {
    sha256: String,
    accepted_at: DateTime<Utc>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Legal {
    free: Option<Acceptance>,
    pro: Option<Acceptance>,
    #[serde(default)]
    pub pro_nda_accepted: bool,
}

fn digest(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

impl Legal {
    pub fn load(dir: &Path) -> Result<Self> {
        match fs::read(dir.join("legal.json")) {
            Ok(data) => serde_json::from_slice(&data).context("Revisa legal.json"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn accepted(&self, pro: bool) -> bool {
        let (record, text) = if pro {
            (&self.pro, PRO_NDA_TEXT)
        } else {
            (&self.free, FREE_EULA_TEXT)
        };
        record
            .as_ref()
            .is_some_and(|entry| entry.sha256 == digest(text))
    }

    pub fn accept(&mut self, dir: &Path, phrase: Option<&str>) -> Result<()> {
        let (slot, text) = if let Some(input) = phrase {
            ensure!(input == PHRASE, "Escribe exactamente «{PHRASE}»");
            (&mut self.pro, PRO_NDA_TEXT)
        } else {
            (&mut self.free, FREE_EULA_TEXT)
        };
        let old = slot.replace(Acceptance {
            sha256: digest(text),
            accepted_at: Utc::now(),
        });
        let previous = self.pro_nda_accepted;
        self.pro_nda_accepted |= phrase.is_some();
        let result = crate::config::save(dir, "legal.json", &serde_json::to_vec_pretty(self)?);
        if result.is_err() {
            if phrase.is_some() {
                self.pro_nda_accepted = previous;
                self.pro = old;
            } else {
                self.free = old;
            }
        }
        result
    }
}

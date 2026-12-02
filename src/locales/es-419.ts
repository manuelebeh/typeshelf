/** Latin American Spanish: the Spanish of Spain, with what differs. */
import { esES } from "./es-ES";

export const es419: Record<string, string> = {
  ...esES,
  "{name} not found on this computer": "{name} no se encuentra en este computadora",
  "Plugins talk to Typeshelf on this computer only (127.0.0.1). Web pages cannot use this connection.": "Los plugins hablan con Typeshelf solo en este computadora (127.0.0.1). Las páginas web no pueden usar esta conexión.",
  "Not available on this computer": "No disponible en este computadora",
  "Open as view-only on this computer": "Abrir como solo lectura en este computadora",
  "The document uses version {wanted}, this computer has {found}": "El documento usa la versión {wanted}, este computadora tiene la {found}",
};

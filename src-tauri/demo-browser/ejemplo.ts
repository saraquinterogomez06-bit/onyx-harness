export interface Tarea {
  nombre: string
  completada: boolean
}

export function pendientes(tareas: Tarea[]) {
  return tareas.filter(tarea => !tarea.completada)
}

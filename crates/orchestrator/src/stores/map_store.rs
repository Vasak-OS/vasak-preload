//! Almacén de mapeos de memoria.

#![forbid(unsafe_code)]

use crate::domain::{MapId, MapKey, MapSegment};
use slotmap::SlotMap;

#[derive(Debug, Default, Clone)]
pub struct MapStore {
    inner: SlotMap<MapId, MapSegment>,
    by_key: std::collections::HashMap<MapKey, MapId>,
}

impl MapStore {
    pub fn ensure(&mut self, segment: MapSegment) -> MapId {
        let key = segment.key();
        if let Some(&id) = self.by_key.get(&key) {
            // Actualizar tiempo
            if let Some(existing) = self.inner.get_mut(id) {
                existing.update_time = segment.update_time;
            }
            return id;
        }
        let id = self.inner.insert(segment);
        self.by_key.insert(key, id);
        id
    }

    pub fn ensure_with_flag(&mut self, segment: MapSegment) -> (MapId, bool) {
        let key = segment.key();
        if let Some(&id) = self.by_key.get(&key) {
            if let Some(existing) = self.inner.get_mut(id) {
                existing.update_time = segment.update_time;
            }
            return (id, false);
        }
        let id = self.inner.insert(segment);
        self.by_key.insert(key, id);
        (id, true)
    }

    /// Olvida un mapa. Sin esto el almacén sólo crece: cada archivo mapeado
    /// alguna vez (journals, caches, bases) queda para siempre.
    pub fn remove(&mut self, id: MapId) {
        if let Some(segment) = self.inner.remove(id) {
            self.by_key.remove(&segment.key());
        }
    }

    pub fn get(&self, id: MapId) -> Option<&MapSegment> {
        self.inner.get(id)
    }

    pub fn get_mut(&mut self, id: MapId) -> Option<&mut MapSegment> {
        self.inner.get_mut(id)
    }

    pub fn id_by_key(&self, key: &MapKey) -> Option<MapId> {
        self.by_key.get(key).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (MapId, &MapSegment)> {
        self.inner.iter()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn el_almacen_esta_vacio_al_crearse_y_deja_de_estarlo_con_un_mapeo() {
        let mut store = MapStore::default();
        assert!(store.is_empty());

        store.ensure(MapSegment::new(
            PathBuf::from("/usr/lib/libc.so"),
            0,
            4096,
            0,
        ));

        assert!(!store.is_empty());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn quitar_un_mapa_lo_saca_del_almacen_y_del_indice_por_clave() {
        let mut store = MapStore::default();
        let seg = MapSegment::new(PathBuf::from("/usr/lib/libc.so"), 0, 4096, 0);
        let key = seg.key();
        let id = store.ensure(seg);

        store.remove(id);

        assert_eq!(store.len(), 0);
        assert!(store.get(id).is_none());
        assert!(store.id_by_key(&key).is_none());
    }
}

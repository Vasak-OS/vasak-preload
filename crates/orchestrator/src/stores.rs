//! Almacenes de datos en memoria.

#![forbid(unsafe_code)]

mod active_set;
mod edge_key;
mod exe_map_index;
mod exe_store;
mod map_store;
mod markov_graph;

pub use active_set::ActiveSet;
pub use edge_key::EdgeKey;
pub use exe_map_index::ExeMapIndex;
pub use exe_store::ExeStore;
pub use map_store::MapStore;
pub use markov_graph::MarkovGraph;

use crate::domain::{ExeId, ExeKey, MapId, MapSegment, MarkovState};
use std::collections::HashSet;

#[derive(Debug, Default, Clone)]
pub struct Stores {
    pub exes: ExeStore,
    pub maps: MapStore,
    pub exe_maps: ExeMapIndex,
    pub markov: MarkovGraph,
    pub active: ActiveSet,
    pub model_time: u64,
    pub last_accounting_time: u64,
    /// El conjunto activo se reconstruyó al cargar (ejecutables vistos en la
    /// ventana), no se observó corriendo. El primer tick tras cargar no debe
    /// tomarlo como «corría antes» o inventa transiciones; el updater lo
    /// consume en ese tick.
    pub active_reconstructed: bool,
}

impl Stores {
    pub fn ensure_exe(&mut self, key: ExeKey) -> ExeId {
        self.exes.ensure(key)
    }

    pub fn ensure_map(&mut self, segment: MapSegment) -> MapId {
        self.maps.ensure(segment)
    }

    pub fn ensure_map_with_flag(&mut self, segment: MapSegment) -> (MapId, bool) {
        self.maps.ensure_with_flag(segment)
    }

    pub fn attach_map(&mut self, exe_id: ExeId, map_id: MapId) {
        self.exe_maps.attach(exe_id, map_id);
    }

    pub fn ensure_markov_edge(&mut self, a: ExeId, b: ExeId, now: u64, state: MarkovState) -> bool {
        self.markov.ensure_edge(a, b, now, state)
    }

    pub fn active_exes(&self) -> HashSet<ExeId> {
        self.active.exes()
    }

    /// Olvida los mapas no vistos desde `min_update_time` y los desprende de
    /// sus ejecutables. Sin esto el modelo crece sin tope: cada archivo que
    /// algún proceso mapeó alguna vez (journals, caches, bases) se queda para
    /// siempre, el snapshot se infla a cientos de MB y reescribirlo entero en
    /// cada autoguardado quema CPU y disco.
    pub fn prune_stale_maps(&mut self, min_update_time: u64) {
        let stale: Vec<MapId> = self
            .maps
            .iter()
            .filter(|(_, m)| m.update_time < min_update_time)
            .map(|(id, _)| id)
            .collect();
        for map_id in stale {
            self.exe_maps.remove_map(map_id);
            self.maps.remove(map_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_at(path: &str, time: u64) -> MapSegment {
        MapSegment::new(path.into(), 0, 4096, time)
    }

    #[test]
    fn la_poda_olvida_el_mapa_viejo_y_lo_desprende_de_su_exe() {
        let mut stores = Stores::default();
        let exe = stores.ensure_exe(ExeKey::new("/usr/bin/app".into()));
        let viejo = map_at("/var/lib/viejo.dat", 10);
        let key_viejo = viejo.key();
        let viejo_id = stores.ensure_map(viejo);
        stores.attach_map(exe, viejo_id);

        stores.prune_stale_maps(11);

        assert_eq!(stores.maps.len(), 0);
        assert!(stores.maps.id_by_key(&key_viejo).is_none());
        assert!(stores.exe_maps.maps_for_exe(exe).is_empty());
        assert!(stores.exe_maps.exes_for_map(viejo_id).is_empty());
    }

    #[test]
    fn la_poda_conserva_el_mapa_dentro_de_la_ventana() {
        let mut stores = Stores::default();
        let exe = stores.ensure_exe(ExeKey::new("/usr/bin/app".into()));
        let viejo_id = stores.ensure_map(map_at("/viejo", 10));
        let reciente_id = stores.ensure_map(map_at("/reciente", 100));
        let justo_id = stores.ensure_map(map_at("/justo", 50));
        for id in [viejo_id, reciente_id, justo_id] {
            stores.attach_map(exe, id);
        }

        stores.prune_stale_maps(50);

        assert_eq!(stores.maps.len(), 2);
        let mut quedan = stores.exe_maps.maps_for_exe(exe);
        quedan.sort();
        let mut esperados = vec![reciente_id, justo_id];
        esperados.sort();
        assert_eq!(quedan, esperados);
    }

    #[test]
    fn la_poda_de_un_mapa_compartido_lo_quita_de_todos_los_exes() {
        let mut stores = Stores::default();
        let a = stores.ensure_exe(ExeKey::new("/usr/bin/a".into()));
        let b = stores.ensure_exe(ExeKey::new("/usr/bin/b".into()));
        let id = stores.ensure_map(map_at("/compartido", 1));
        stores.attach_map(a, id);
        stores.attach_map(b, id);

        stores.prune_stale_maps(2);

        assert!(stores.exe_maps.maps_for_exe(a).is_empty());
        assert!(stores.exe_maps.maps_for_exe(b).is_empty());
    }
}

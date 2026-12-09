//! Port of `tools.move`: `MoveGesture`, `Connector`, `SearchNode`, `AvoidanceMap`,
//! `ConnectionData`, `MoveResult` and the part of `ReplacementMap` they use.
//!
//! Moving a selection with the Edit tool keeps its connections: the wires that touched the
//! selection are shortened, extended or re-routed (A* search on the 10-pixel grid).
//!
//! NOTE: the original runs the search on a background thread with a 10 second budget and uses
//! `Collections.shuffle` for the 3rd and later orderings; the port runs it synchronously with a
//! fixed shuffle (see QUIRKS.md). Connections are processed in location order, not in Java's
//! `HashSet` order.

// line-by-line ports of the Java conditions
#![allow(clippy::collapsible_if, clippy::collapsible_match)]

use crate::circuit::Circuit;
use crate::data::{Direction, Location};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

const MAX_ORDERING_TRIES: usize = 10;
const MAX_SEARCH_ITERATIONS: i32 = 20000;
const CROSSING_PENALTY: i32 = 20;
const TURN_PENALTY: i32 = 50;

/// A wire as `Wire.equals` sees it: its two end points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WireKey(pub (i32, i32), pub (i32, i32));

impl WireKey {
    pub fn of(e0: Location, e1: Location) -> WireKey {
        // `Wire.create` orders the ends along the wire
        let (a, b) = (e0, e1);
        let swap = if a.x() == b.x() {
            a.y() > b.y()
        } else {
            a.x() > b.x()
        };
        let (a, b) = if swap { (b, a) } else { (a, b) };
        WireKey((a.x(), a.y()), (b.x(), b.y()))
    }
    pub fn e0(self) -> Location {
        Location::create(self.0 .0, self.0 .1, false)
    }
    pub fn e1(self) -> Location {
        Location::create(self.1 .0, self.1 .1, false)
    }
    fn is_vertical(self) -> bool {
        self.0 .0 == self.1 .0
    }
    fn ends_at(self, p: Location) -> bool {
        self.e0() == p || self.e1() == p
    }
    fn other_end(self, p: Location) -> Location {
        if p == self.e0() {
            self.e1()
        } else {
            self.e0()
        }
    }
    /// `Wire.contains(Location)` (tolerates +-2 across the wire)
    fn contains(self, q: Location) -> bool {
        let (e0, e1) = (self.e0(), self.e1());
        if self.is_vertical() {
            let wx = e0.x();
            q.x() >= wx - 2 && q.x() <= wx + 2 && e0.y() <= q.y() && q.y() <= e1.y()
        } else {
            let wy = e0.y();
            q.y() >= wy - 2 && q.y() <= wy + 2 && e0.x() <= q.x() && q.x() <= e1.x()
        }
    }
    /// `WireIterator`: the locations every 10 pixels from end 0 to end 1.
    fn locations(self) -> Vec<Location> {
        let (e0, e1) = (self.e0(), self.e1());
        let (mut cx, mut cy) = (e0.x(), e0.y());
        let (mut dx, mut dy) = (e1.x(), e1.y());
        let delta_x = if cx < dx {
            10
        } else if cx > dx {
            -10
        } else {
            0
        };
        let delta_y = if cy < dy {
            10
        } else if cy > dy {
            -10
        } else {
            0
        };
        if (dx - cx) % 10 != 0 {
            dx = cx + delta_x * ((dx - cx) / 10);
        }
        if (dy - cy) % 10 != 0 {
            dy = cy + delta_y * ((dy - cy) / 10);
        }
        let mut out = Vec::new();
        loop {
            out.push(Location::create(cx, cy, true));
            let done = cx == dx && cy == dy;
            cx += delta_x;
            cy += delta_y;
            if done {
                break;
            }
        }
        out
    }
}

/// `Connector.ALLOW_*`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Allow {
    Neither,
    Vertical,
    Horizontal,
}

/// The things that move: component ids and wire keys.
#[derive(Clone, Debug, Default)]
pub struct Selected {
    pub comps: HashSet<u32>,
    pub wires: HashSet<WireKey>,
}

/// `ConnectionData`
#[derive(Clone, Debug)]
pub struct ConnectionData {
    pub loc: Location,
    dir: Option<Direction>,
    wire_path: Vec<WireKey>,
    wire_path_start: Location,
}

/// The part of `ReplacementMap` that `Connector` fills.
#[derive(Clone, Debug, Default)]
pub struct Replacements {
    map: BTreeMap<WireKey, BTreeSet<WireKey>>,
    inverse: BTreeMap<WireKey, BTreeSet<WireKey>>,
}

impl Replacements {
    fn add(&mut self, w: WireKey) {
        self.inverse.insert(w, BTreeSet::new());
    }
    fn remove(&mut self, w: WireKey) {
        self.map.insert(w, BTreeSet::new());
    }
    fn replace(&mut self, a: WireKey, b: WireKey) {
        self.map.entry(a).or_default().insert(b);
        self.inverse.entry(b).or_default().insert(a);
    }
    /// `getRemovals()`
    pub fn removals(&self) -> Vec<WireKey> {
        self.map.keys().copied().collect()
    }
    /// `getAdditions()`
    pub fn additions(&self) -> Vec<WireKey> {
        self.inverse.keys().copied().collect()
    }
}

/// `MoveResult`
#[derive(Clone, Debug)]
pub struct MoveResult {
    pub replacements: Replacements,
    unsatisfied: Vec<ConnectionData>,
    total_distance: i32,
}

impl MoveResult {
    /// Where a connection could not be kept (`getUnconnectedLocations`).
    pub fn unconnected_locations(&self) -> Vec<Location> {
        self.unsatisfied.iter().map(|c| c.loc).collect()
    }
    /// `getWiresToAdd`
    pub fn wires_to_add(&self) -> Vec<WireKey> {
        self.replacements.additions()
    }
}

// ---- circuit access ----

/// `circuit.getComponents(loc)`: (component ids with an end at `loc`, wires ending there)
fn things_at(c: &Circuit, loc: Location) -> (Vec<u32>, Vec<WireKey>) {
    let mut comps = Vec::new();
    for k in &c.components {
        if c.comp_ports(k).iter().any(|p| p.loc == loc) {
            comps.push(k.id);
        }
    }
    let wires = c
        .wires
        .iter()
        .filter(|w| w.e0 == loc || w.e1 == loc)
        .map(|w| WireKey::of(w.e0, w.e1))
        .collect();
    (comps, wires)
}

fn find_wire(
    c: &Circuit,
    loc: Location,
    ignore: &Selected,
    ignore_wire: Option<WireKey>,
) -> Option<WireKey> {
    let (comps, wires) = things_at(c, loc);
    let mut ret: Option<WireKey> = None;
    for id in comps {
        if !ignore.comps.contains(&id) {
            return None; // a non-wire component other than the ignored ones
        }
    }
    for w in wires {
        if !ignore.wires.contains(&w) && Some(w) != ignore_wire {
            if ret.is_none() {
                ret = Some(w);
            } else {
                return None;
            }
        }
    }
    ret
}

// ---- AvoidanceMap ----

#[derive(Clone, Default)]
struct Avoid {
    map: HashMap<Location, Allow>,
}

impl Avoid {
    fn mark_all(&mut self, c: &Circuit, sel: &Selected, dx: i32, dy: i32) {
        for w in &sel.wires {
            self.mark_wire(*w, dx, dy);
        }
        for id in &sel.comps {
            if let Some(k) = c.component(*id) {
                self.mark_component(k.bounds(), dx, dy);
            }
        }
    }

    fn mark_component(&mut self, bds: crate::data::Bounds, dx: i32, dy: i32) {
        let translated = dx != 0 || dy != 0;
        let mut x0 = bds.x() + dx;
        let mut y0 = bds.y() + dy;
        let x1 = x0 + bds.width();
        let y1 = y0 + bds.height();
        x0 += 9 - (x0 + 9) % 10;
        y0 += 9 - (y0 + 9) % 10;
        let mut x = x0;
        while x <= x1 {
            let mut y = y0;
            while y <= y1 {
                let loc = Location::create(x, y, false);
                let prev = self.map.insert(loc, Allow::Neither);
                if prev != Some(Allow::Neither) {
                    let base = if translated {
                        loc.translate(-dx, -dy)
                    } else {
                        loc
                    };
                    if !bds.contains(base) {
                        match prev {
                            None => {
                                self.map.remove(&loc);
                            }
                            Some(p) => {
                                self.map.insert(loc, p);
                            }
                        }
                    }
                }
                y += 10;
            }
            x += 10;
        }
    }

    fn mark_wire(&mut self, w: WireKey, dx: i32, dy: i32) {
        let translated = dx != 0 || dy != 0;
        let (mut l0, mut l1) = (w.e0(), w.e1());
        if translated {
            l0 = l0.translate(dx, dy);
            l1 = l1.translate(dx, dy);
        }
        self.map.insert(l0, Allow::Neither);
        self.map.insert(l1, Allow::Neither);
        let key = WireKey::of(l0, l1);
        if l0.x() == l1.x() {
            for loc in key.locations() {
                let prev = self.map.insert(loc, Allow::Horizontal);
                if matches!(prev, Some(Allow::Neither) | Some(Allow::Vertical)) {
                    self.map.insert(loc, Allow::Neither);
                }
            }
        } else if l0.y() == l1.y() {
            for loc in key.locations() {
                let prev = self.map.insert(loc, Allow::Vertical);
                if matches!(prev, Some(Allow::Neither) | Some(Allow::Horizontal)) {
                    self.map.insert(loc, Allow::Neither);
                }
            }
        } else {
            panic!("Diagonal wires are not supported.");
        }
    }

    fn unmark_wire(
        &mut self,
        w: WireKey,
        deleted_end: Location,
        unmarkable: Option<&HashSet<Location>>,
    ) {
        let ok = unmarkable.is_none_or(|u| u.contains(&deleted_end));
        if ok {
            self.map.remove(&deleted_end);
        }
        let (l0, l1) = (w.e0(), w.e1());
        if l0.x() == l1.x() {
            for loc in w.locations() {
                if ok {
                    let prev = self.map.remove(&loc);
                    if prev == Some(Allow::Horizontal) {
                        self.map.insert(loc, Allow::Vertical);
                    }
                }
            }
        } else if l0.y() == l1.y() {
            for loc in w.locations() {
                if ok {
                    let prev = self.map.remove(&loc);
                    if prev != Some(Allow::Vertical) {
                        self.map.insert(loc, Allow::Horizontal);
                    }
                }
            }
        } else {
            panic!("Diagonal wires are not supported.");
        }
    }
}

// ---- SearchNode ----

struct SearchNode {
    loc: Location,
    dir: Option<Direction>,
    conn_dir: Option<Direction>,
    dest: Location,
    dist: i32,
    heur: i32,
    extends_wire: bool,
    prev: Option<Rc<SearchNode>>,
}

fn dir_hash(d: Option<Direction>) -> i32 {
    d.map_or(0, |d| d.java_hash_code())
}

impl SearchNode {
    fn new_start(
        conn_dir: Option<Direction>,
        src: Location,
        src_dir: Option<Direction>,
        dst: Location,
    ) -> Rc<SearchNode> {
        SearchNode::make(src, src_dir, conn_dir, dst, 0, src_dir.is_some(), None)
    }

    fn make(
        loc: Location,
        dir: Option<Direction>,
        conn_dir: Option<Direction>,
        dest: Location,
        dist: i32,
        extends_wire: bool,
        prev: Option<Rc<SearchNode>>,
    ) -> Rc<SearchNode> {
        let mut n = SearchNode {
            loc,
            dir,
            conn_dir,
            dest,
            dist,
            heur: 0,
            extends_wire,
            prev,
        };
        n.heur = dist + n.heuristic();
        Rc::new(n)
    }

    fn heuristic(&self) -> i32 {
        let (cur, dst, cur_dir) = (self.loc, self.dest, self.dir);
        let dx = dst.x() - cur.x();
        let dy = dst.y() - cur.y();
        let mut ret = -1;
        if self.extends_wire {
            ret = -1;
            match cur_dir {
                Some(Direction::East) => {
                    if dx > 0 {
                        ret = dx / 10 * 9 + dy.abs();
                    }
                }
                Some(Direction::West) => {
                    if dx < 0 {
                        ret = -dx / 10 * 9 + dy.abs();
                    }
                }
                Some(Direction::South) => {
                    if dy > 0 {
                        ret = dx.abs() + dy / 10 * 9;
                    }
                }
                Some(Direction::North) => {
                    if dy < 0 {
                        ret = dx.abs() - dy / 10 * 9;
                    }
                }
                None => {}
            }
        }
        if ret < 0 {
            ret = dx.abs() + dy.abs();
        }
        let mut penalize_double_turn = false;
        match cur_dir {
            Some(Direction::East) => penalize_double_turn = dx < 0,
            Some(Direction::West) => penalize_double_turn = dx > 0,
            Some(Direction::North) => penalize_double_turn = dy > 0,
            Some(Direction::South) => penalize_double_turn = dy < 0,
            None => {
                if dx != 0 || dy != 0 {
                    ret += TURN_PENALTY;
                }
            }
        }
        if penalize_double_turn {
            ret += 2 * TURN_PENALTY;
        } else if dx != 0 && dy != 0 {
            ret += TURN_PENALTY;
        }
        ret
    }

    fn hash_code(&self) -> i32 {
        (self
            .loc
            .java_hash_code()
            .wrapping_mul(31)
            .wrapping_add(dir_hash(self.dir)))
        .wrapping_mul(31)
        .wrapping_add(self.dest.java_hash_code())
    }

    /// `compareTo`
    fn compare(&self, o: &SearchNode) -> i32 {
        let ret = self.heur.wrapping_sub(o.heur);
        if ret == 0 {
            self.hash_code().wrapping_sub(o.hash_code())
        } else {
            ret
        }
    }

    fn key(&self) -> (Location, Option<Direction>, Location) {
        (self.loc, self.dir, self.dest)
    }

    fn is_destination(&self) -> bool {
        self.dest == self.loc
    }

    fn is_start(&self) -> bool {
        self.prev.is_none()
    }

    fn next(self: &Rc<SearchNode>, move_dir: Direction, crossing: bool) -> Option<Rc<SearchNode>> {
        let mut new_dist = self.dist;
        let next_loc = self.loc.translate_dir(move_dir, 10);
        let ex_wire = self.extends_wire && Some(move_dir) == self.conn_dir;
        new_dist += if ex_wire { 9 } else { 10 };
        if crossing {
            new_dist += CROSSING_PENALTY;
        }
        if Some(move_dir) != self.dir {
            new_dist += TURN_PENALTY;
        }
        if next_loc.x() < 0 || next_loc.y() < 0 {
            None
        } else {
            Some(SearchNode::make(
                next_loc,
                Some(move_dir),
                self.conn_dir,
                self.dest,
                new_dist,
                ex_wire,
                Some(self.clone()),
            ))
        }
    }
}

/// `java.util.PriorityQueue` (binary heap, same sift order, so ties break the same way).
struct JavaPq {
    q: Vec<Rc<SearchNode>>,
}

impl JavaPq {
    fn from_list(nodes: &[Rc<SearchNode>]) -> JavaPq {
        let mut pq = JavaPq { q: nodes.to_vec() };
        let n = pq.q.len();
        if n > 1 {
            let mut i = (n >> 1) as isize - 1;
            while i >= 0 {
                let x = pq.q[i as usize].clone();
                pq.sift_down(i as usize, x);
                i -= 1;
            }
        }
        pq
    }

    fn is_empty(&self) -> bool {
        self.q.is_empty()
    }

    fn add(&mut self, x: Rc<SearchNode>) {
        let k = self.q.len();
        self.q.push(x.clone());
        self.sift_up(k, x);
    }

    fn sift_up(&mut self, mut k: usize, x: Rc<SearchNode>) {
        while k > 0 {
            let parent = (k - 1) >> 1;
            let e = self.q[parent].clone();
            if x.compare(&e) >= 0 {
                break;
            }
            self.q[k] = e;
            k = parent;
        }
        self.q[k] = x;
    }

    fn sift_down(&mut self, mut k: usize, x: Rc<SearchNode>) {
        let n = self.q.len();
        let half = n >> 1;
        while k < half {
            let mut child = 2 * k + 1;
            let mut c = self.q[child].clone();
            let right = child + 1;
            if right < n && c.compare(&self.q[right]) > 0 {
                child = right;
                c = self.q[child].clone();
            }
            if x.compare(&c) <= 0 {
                break;
            }
            self.q[k] = c;
            k = child;
        }
        self.q[k] = x;
    }

    fn remove(&mut self) -> Option<Rc<SearchNode>> {
        if self.q.is_empty() {
            return None;
        }
        let result = self.q[0].clone();
        let x = self.q.pop().unwrap();
        if !self.q.is_empty() {
            self.sift_down(0, x);
        }
        Some(result)
    }
}

// ---- Connector ----

fn compute_connections(c: &Circuit, sel: &Selected) -> Vec<ConnectionData> {
    if sel.comps.is_empty() && sel.wires.is_empty() {
        return Vec::new();
    }
    // first identify locations that might be connected
    let mut seen: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut raw: Vec<(i32, (i32, i32))> = Vec::new();
    let mut add = |l: Location| {
        if seen.insert((l.x(), l.y())) {
            raw.push((l.java_hash_code(), (l.x(), l.y())));
        }
    };
    let mut ids: Vec<u32> = sel.comps.iter().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if let Some(k) = c.component(id) {
            for p in c.comp_ports(k).iter() {
                add(p.loc);
            }
        }
    }
    let mut ws: Vec<WireKey> = sel.wires.iter().copied().collect();
    ws.sort();
    for w in ws {
        add(w.e0());
        add(w.e1());
    }
    raw.sort_by_key(|(_, l)| *l);
    let locs: Vec<(i32, i32)> = raw.into_iter().map(|(_, l)| l).collect();
    // now see which of them require connection
    let mut conns = Vec::new();
    for l in locs {
        let loc = Location::create(l.0, l.1, false);
        let (comps, wires) = things_at(c, loc);
        let found = comps.iter().any(|id| !sel.comps.contains(id))
            || wires.iter().any(|w| !sel.wires.contains(w));
        if !found {
            continue;
        }
        let last_on_path = find_wire(c, loc, sel, None);
        let (wire_path, wire_path_start);
        match last_on_path {
            None => {
                wire_path = Vec::new();
                wire_path_start = loc;
            }
            Some(last) => {
                let mut path = Vec::new();
                let mut cur = loc;
                let mut wire = Some(last);
                while let Some(w) = wire {
                    path.push(w);
                    cur = w.other_end(cur);
                    wire = find_wire(c, cur, sel, Some(w));
                }
                path.reverse();
                wire_path = path;
                wire_path_start = cur;
            }
        }
        let dir = last_on_path.map(|last| {
            let other = last.other_end(loc);
            let dx = loc.x() - other.x();
            let dy = loc.y() - other.y();
            if dx.abs() > dy.abs() {
                if dx > 0 {
                    Direction::East
                } else {
                    Direction::West
                }
            } else if dy > 0 {
                Direction::South
            } else {
                Direction::North
            }
        });
        conns.push(ConnectionData {
            loc,
            dir,
            wire_path,
            wire_path_start,
        });
    }
    conns
}

fn prune_impossible(
    connects: &mut Vec<ConnectionData>,
    avoid: &Avoid,
    dx: i32,
    dy: i32,
) -> Vec<ConnectionData> {
    let path_wires: Vec<WireKey> = connects
        .iter()
        .flat_map(|c| c.wire_path.iter().copied())
        .collect();
    let mut impossible = Vec::new();
    let mut keep = Vec::new();
    for conn in connects.drain(..) {
        let dest = conn.loc.translate(dx, dy);
        if avoid.map.contains_key(&dest) {
            let in_path = path_wires.iter().any(|w| w.contains(dest));
            if !in_path {
                impossible.push(conn);
                continue;
            }
        }
        keep.push(conn);
    }
    *connects = keep;
    impossible
}

fn sort_connects(connects: &mut [ConnectionData], dx: i32, dy: i32) {
    connects.sort_by(|ac, bc| {
        let (a, b) = (ac.loc, bc.loc);
        let abx = a.x() - b.x();
        let aby = a.y() - b.y();
        (abx * dx + aby * dy).cmp(&0)
    });
}

fn process_connection(
    conn: &ConnectionData,
    dx: i32,
    dy: i32,
    conn_locs: &mut HashSet<Location>,
    conn_nodes: &mut Vec<Rc<SearchNode>>,
    sel_avoid: &Avoid,
) {
    let cur = conn.loc;
    let dest = cur.translate(dx, dy);
    if !sel_avoid.map.contains_key(&cur) {
        let preferred = conn.dir.unwrap_or(if dx.abs() > dy.abs() {
            if dx > 0 {
                Direction::East
            } else {
                Direction::West
            }
        } else if dy > 0 {
            Direction::South
        } else {
            Direction::North
        });
        conn_locs.insert(cur);
        conn_nodes.push(SearchNode::new_start(conn.dir, cur, Some(preferred), dest));
    }
    for wire in &conn.wire_path {
        for loc in wire.locations() {
            if !sel_avoid.map.contains_key(&loc) || loc == dest {
                if conn_locs.insert(loc) {
                    let mut dir = None;
                    if wire.ends_at(loc) {
                        if wire.is_vertical() {
                            let y0 = loc.y();
                            let y1 = wire.other_end(loc).y();
                            dir = Some(if y0 < y1 {
                                Direction::North
                            } else {
                                Direction::South
                            });
                        } else {
                            let x0 = loc.x();
                            let x1 = wire.other_end(loc).x();
                            dir = Some(if x0 < x1 {
                                Direction::West
                            } else {
                                Direction::East
                            });
                        }
                    }
                    conn_nodes.push(SearchNode::new_start(conn.dir, loc, dir, dest));
                }
            }
        }
    }
}

fn find_shortest_path(
    nodes: &[Rc<SearchNode>],
    path_locs: &HashSet<Location>,
    avoid: &Avoid,
) -> Option<Rc<SearchNode>> {
    let mut q = JavaPq::from_list(nodes);
    let mut visited: HashSet<(Location, Option<Direction>, Location)> = HashSet::new();
    let mut iters = 0;
    while !q.is_empty() && iters < MAX_SEARCH_ITERATIONS {
        iters += 1;
        let node = q.remove()?;
        if node.is_destination() {
            return Some(node);
        }
        if !visited.insert(node.key()) {
            continue;
        }
        let loc = node.loc;
        let mut dir = node.dir;
        let mut allowed = avoid.map.get(&loc).copied();
        if allowed.is_some() && node.is_start() && path_locs.contains(&loc) {
            allowed = None;
        }
        let neighbors;
        match allowed {
            Some(Allow::Neither) => neighbors = 0,
            Some(Allow::Vertical) => match dir {
                None => {
                    dir = Some(Direction::North);
                    neighbors = 2;
                }
                Some(Direction::North) | Some(Direction::South) => neighbors = 1,
                _ => neighbors = 0,
            },
            Some(Allow::Horizontal) => match dir {
                None => {
                    dir = Some(Direction::East);
                    neighbors = 2;
                }
                Some(Direction::East) | Some(Direction::West) => neighbors = 1,
                _ => neighbors = 0,
            },
            None => {
                if dir.is_none() {
                    dir = Some(Direction::North);
                    neighbors = 4;
                } else {
                    neighbors = 3;
                }
            }
        }
        let Some(dir) = dir else { continue };
        for i in 0..neighbors {
            let o_dir = match i {
                0 => dir,
                1 => {
                    if neighbors == 2 {
                        dir.reverse()
                    } else {
                        dir.left()
                    }
                }
                2 => dir.right(),
                _ => dir.reverse(),
            };
            if let Some(next) = node.next(o_dir, allowed.is_some()) {
                if !visited.contains(&next.key()) {
                    q.add(next);
                }
            }
        }
    }
    None
}

fn convert_to_path(last: &Rc<SearchNode>) -> Vec<Location> {
    let mut next = last.clone();
    let mut prev = last.prev.clone();
    let mut ret = vec![next.loc];
    while let Some(p) = prev {
        if p.dir != next.dir {
            ret.push(p.loc);
        }
        prev = p.prev.clone();
        next = p;
    }
    if *ret.last().unwrap() != next.loc {
        ret.push(next.loc);
    }
    ret.reverse();
    ret
}

fn process_path(
    path: &[Location],
    conn: &ConnectionData,
    avoid: &mut Avoid,
    repl: &mut Replacements,
    unmarkable: &HashSet<Location>,
) {
    let mut it = path.iter();
    let mut loc0 = *it.next().unwrap();
    if loc0 != conn.loc {
        let mut path_loc = conn.wire_path_start;
        let mut found = loc0 == path_loc;
        for wire in &conn.wire_path {
            let next_loc = wire.other_end(path_loc);
            if found {
                // existing wire will be removed
                repl.remove(*wire);
                avoid.unmark_wire(*wire, next_loc, Some(unmarkable));
            } else if wire.contains(loc0) {
                // wires after this will be removed
                found = true;
                if loc0 != next_loc {
                    avoid.unmark_wire(*wire, next_loc, Some(unmarkable));
                    let shortened = WireKey::of(path_loc, loc0);
                    repl.replace(*wire, shortened);
                    avoid.mark_wire(shortened, 0, 0);
                }
            }
            path_loc = next_loc;
        }
    }
    for &loc1 in it {
        let new_wire = WireKey::of(loc0, loc1);
        repl.add(new_wire);
        avoid.mark_wire(new_wire, 0, 0);
        loc0 = loc1;
    }
}

#[allow(clippy::too_many_arguments)]
fn try_list(
    c: &Circuit,
    sel: &Selected,
    fixed: &Avoid,
    connects: &[ConnectionData],
    dx: i32,
    dy: i32,
    path_locs: &HashMap<Location, HashSet<Location>>,
    init_nodes: &HashMap<Location, Vec<Rc<SearchNode>>>,
) -> MoveResult {
    let mut avoid = fixed.clone();
    avoid.mark_all(c, sel, dx, dy);
    let mut replacements = Replacements::default();
    let mut unconnected = Vec::new();
    let mut total_distance = 0;
    for conn in connects {
        let conn_nodes = &init_nodes[&conn.loc];
        let conn_path_locs = &path_locs[&conn.loc];
        match find_shortest_path(conn_nodes, conn_path_locs, &avoid) {
            Some(node) => {
                total_distance += node.dist;
                let path = convert_to_path(&node);
                process_path(&path, conn, &mut avoid, &mut replacements, conn_path_locs);
            }
            None => unconnected.push(conn.clone()),
        }
    }
    MoveResult {
        replacements,
        unsatisfied: unconnected,
        total_distance,
    }
}

/// A deterministic stand-in for `Collections.shuffle`.
fn shuffle(v: &mut [ConnectionData], seed: &mut u64) {
    for i in (1..v.len()).rev() {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = ((*seed >> 33) as usize) % (i + 1);
        v.swap(i, j);
    }
}

/// `Connector.computeWires` for moving the selection `sel` of `c` by (dx, dy).
pub fn compute_move(c: &Circuit, sel: &Selected, dx: i32, dy: i32) -> MoveResult {
    let mut base_connects = compute_connections(c, sel);
    // `getFixedAvoidanceMap`: everything that does not move
    let mut fixed = Avoid::default();
    {
        let others = Selected {
            comps: c
                .components
                .iter()
                .map(|k| k.id)
                .filter(|id| !sel.comps.contains(id))
                .collect(),
            wires: c
                .wires
                .iter()
                .map(|w| WireKey::of(w.e0, w.e1))
                .filter(|w| !sel.wires.contains(w))
                .collect(),
        };
        fixed.mark_all(c, &others, 0, 0);
    }
    let impossible = prune_impossible(&mut base_connects, &fixed, dx, dy);

    let mut sel_avoid = Avoid::default();
    sel_avoid.mark_all(c, sel, dx, dy);
    let mut path_locs = HashMap::new();
    let mut init_nodes = HashMap::new();
    for conn in &base_connects {
        let mut conn_locs = HashSet::new();
        let mut conn_nodes = Vec::new();
        process_connection(conn, dx, dy, &mut conn_locs, &mut conn_nodes, &sel_avoid);
        path_locs.insert(conn.loc, conn_locs);
        init_nodes.insert(conn.loc, conn_nodes);
    }

    let tries = match base_connects.len() {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 8,
        _ => MAX_ORDERING_TRIES,
    };
    let mut best: Option<MoveResult> = None;
    let mut seed = 0x5eed_u64;
    for try_num in 0..tries {
        let mut connects = base_connects.clone();
        if try_num < 2 {
            sort_connects(&mut connects, dx, dy);
            if try_num == 1 {
                connects.reverse();
            }
        } else {
            shuffle(&mut connects, &mut seed);
        }
        let cand = try_list(c, sel, &fixed, &connects, dx, dy, &path_locs, &init_nodes);
        best = Some(match best {
            None => cand,
            Some(b) => {
                let (u1, u2) = (b.unsatisfied.len(), cand.unsatisfied.len());
                if u2 < u1 || (u2 == u1 && cand.total_distance < b.total_distance) {
                    cand
                } else {
                    b
                }
            }
        });
    }
    match best {
        None => MoveResult {
            replacements: Replacements::default(),
            unsatisfied: impossible,
            total_distance: 0,
        },
        Some(mut b) => {
            b.unsatisfied.extend(impossible);
            b
        }
    }
}

impl Circuit {
    /// `CircuitMutation.replace(ReplacementMap)` for wires: removes the replaced/removed wires,
    /// adds the new ones, then `WireRepair` merges and splits.
    pub fn apply_wire_replacements(&mut self, r: &Replacements) {
        let removals: HashSet<WireKey> = r.map.keys().copied().collect();
        let ids: Vec<u32> = self
            .wires
            .iter()
            .filter(|w| removals.contains(&WireKey::of(w.e0, w.e1)))
            .map(|w| w.id)
            .collect();
        for id in ids {
            self.remove_wire(id);
        }
        for w in r.additions() {
            self.add_wire_raw(w.e0(), w.e1());
        }
        self.repair_wires();
    }

    /// The wire keys for `ids` (wires of the circuit).
    pub fn wire_keys(&self, ids: &[u32]) -> HashSet<WireKey> {
        self.wires
            .iter()
            .filter(|w| ids.contains(&w.id))
            .map(|w| WireKey::of(w.e0, w.e1))
            .collect()
    }
}

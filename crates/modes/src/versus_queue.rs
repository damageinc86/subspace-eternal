//! Waiting for a match: the queue, groups, ratings, and who goes to which
//! copy of the arena ([`crate::versus_hall`]).

use super::*;
use crate::rating;
use crate::versus_hall::{Inner, Want};

/// Who is called into another copy has so long to come (ticks).
const ARRIVE: u32 = 4500;

/// People called to this copy, by team; each with his number and name.
#[derive(Clone, Debug)]
pub(super) struct Coming {
    teams: [Vec<(u32, String)>; 2],
    left: u32,
}

impl Versus {
    /// This arena is copy `arena` of several that share a hall.
    pub fn share(&mut self, hall: Hall, arena: usize) {
        (self.hall, self.arena) = (hall, arena);
    }

    pub(super) fn next(
        &mut self,
        world: &World,
        id: u16,
        arg: &str,
        name: Name,
        out: &mut Vec<Out>,
    ) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let me = h.person(self.arena, id, &name(id));
        if matches!(arg, "-a" | "-auto") {
            let on = !h.again.contains(&me);
            h.again.retain(|a| *a != me);
            if on {
                h.again.push(me);
            }
            out.push(tell(
                id,
                if on {
                    "After each match you wait for the next one."
                } else {
                    "After a match you no longer wait for the next one."
                },
            ));
            if !on || h.queue.has(&me) || self.seat_of(id).is_some() {
                return;
            }
        }
        if self
            .seat_of(id)
            .is_some_and(|i| !self.seats[i].out_of_lives())
            && self.on()
        {
            return out.push(tell(id, "You are in this match already."));
        }
        if let Err(e) = self.spots(world) {
            return out.push(tell(id, format!("No match can be played here: {e}.")));
        }
        if let Some(left) = must_wait(&h, &name(id)) {
            let text = "You left a match before it began, or weren't ready in time. You can wait \
                        for the next one in";
            return out.push(tell(id, format!("{text} {}.", clock(left))));
        }
        let who = match self.together(&h, me) {
            Ok(who) => who,
            Err(text) => return out.push(tell(id, text)),
        };
        // (One of them may wait alone already.)
        if who.len() > 1 && h.queue.place(&who[0]).is_none() {
            for k in &who {
                h.queue.remove(k);
            }
        }
        let now = h.now;
        let new = h.queue.add(&who, now);
        for other in who.iter().filter(|w| new && **w != me) {
            let text = format!("{} waits for a match with your group.", name(id));
            self.post(&mut h, *other, text, out);
        }
        let need = 2 * self.rules.size as usize;
        let mut text = format!(
            "{} {} of {need} pilots waiting, you are number {}.",
            if new {
                "You wait for a match:"
            } else {
                "Still waiting:"
            },
            h.queue.len(),
            h.queue.place(&me).unwrap_or(1)
        );
        let seat =
            self.free_seat(id, "", name).is_some() || h.other(self.arena, |a| a.open).is_some();
        if self.on() || h.arenas.iter().all(|a| !a.free) || seat {
            text += " A match is on.";
            if seat {
                text += " It has a free seat: type ?sub to take it.";
            }
        } else if self.rules.bots && h.queue.len() < need {
            let wait = self.wait_for_bots(&h).div_ceil(100);
            text += &match wait {
                0 => " Bots take the empty seats.".to_owned(),
                s => format!(" Bots take the empty seats in {s} s."),
            };
        }
        out.push(tell(id, text));
    }

    /// To a pilot: at once if he is here, else where he is.
    fn post(&self, h: &mut Inner, no: u32, text: String, out: &mut Vec<Out>) {
        match h.of(no).and_then(|p| p.at) {
            Some((a, id)) if a == self.arena => out.push(tell(id, text)),
            _ => h.mail(no, text),
        }
    }

    pub(super) fn cancel_next(&mut self, id: u16, name: Name) -> bool {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let me = h.person(self.arena, id, &name(id));
        h.again.retain(|a| *a != me);
        h.queue.remove(&me)
    }

    pub(super) fn unqueue(&mut self, id: u16) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        if let Some(no) = h.at(self.arena, id).map(|p| p.no) {
            h.queue.remove(&no);
        }
    }

    /// He spoilt a match: no other one for so many seconds. (Not alone with
    /// bots.)
    pub(super) fn bar(&mut self, world: &World, who: &str, seconds: u32) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        if let Some(no) = h.people.iter().find(|p| p.name == who).map(|p| p.no) {
            h.again.retain(|a| *a != no);
        }
        // (Who was late is taken out of his seat after that.)
        let had = must_wait(&h, who).is_some();
        if world.role == sim::remote::Role::Alone || seconds == 0 || had {
            return;
        }
        let now = h.now;
        h.barred
            .retain(|b| b.0 != who && b.1.wrapping_sub(now) as i32 > 0);
        h.barred
            .push((who.to_owned(), now.wrapping_add(seconds * 100)));
    }

    /// Who queues when `me` does: he, or his group. `Err`: why it can't.
    fn together(&self, h: &Inner, me: u32) -> Result<Vec<u32>, String> {
        let Some(g) = h.groups.of(&me).filter(|g| g.members.len() > 1) else {
            return Ok(vec![me]);
        };
        let (n, size) = (g.members.len(), self.rules.size as usize);
        if g.members[0] != me {
            return Err(format!(
                "{} leads your group: only its leader types ?next. ?group leave to play alone.",
                h.name(g.members[0])
            ));
        }
        if n < size {
            return Err(format!(
                "Your group has {n} of the {size} pilots it takes: ?group invite NAME."
            ));
        }
        let names: Vec<String> = g.members.iter().map(|m| h.name(*m)).collect();
        if let Some(n) = names.iter().find(|n| must_wait(h, n).is_some()) {
            return Err(format!("{n} can't play yet: he left a match."));
        }
        // (A match that is over has no states here any more.)
        let plays = |n: &&String| h.arenas.iter().any(|a| a.plays.contains(n));
        if let Some(n) = names.iter().find(plays) {
            return Err(format!("{n} is in a match still."));
        }
        Ok(g.members.clone())
    }

    pub(super) fn group(&mut self, id: u16, arg: &str, name: Name, out: &mut Vec<Out>) {
        let hall = self.hall.clone();
        let h = &mut *hall.lock();
        let me = h.person(self.arena, id, &name(id));
        let my_name = h.name(me);
        let mut words = arg.splitn(2, char::is_whitespace);
        let what = words.next().unwrap_or_default().to_ascii_lowercase();
        let who = words.next().unwrap_or_default().trim().to_lowercase();
        let size = self.rules.size as usize;
        let find = |h: &Inner, all: Vec<u32>| find(h, &all, &who);
        let mine = h.groups.of(&me).map(|g| g.members.clone());
        let mates = mine.clone().unwrap_or_default();
        let leads = mates.first() == Some(&me);
        let others: Vec<u32> = mates.iter().copied().filter(|m| *m != me).collect();
        let text = match &what[..] {
            "" => match h.groups.of(&me) {
                Some(g) => {
                    let names = |all: &[u32]| -> String {
                        all.iter()
                            .map(|m| h.name(*m))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    let mut t = format!("Your group ({size} make a team): {}", names(&g.members));
                    if !g.invited.is_empty() {
                        t += &format!(". Asked: {}", names(&g.invited));
                    }
                    t + "."
                }
                None => match h.groups.asked(&me).next() {
                    Some(l) => format!("{0} asks you: ?group accept {0}.", h.name(l)),
                    None => "You have no group. ?group invite NAME begins one.".into(),
                },
            },
            "invite" | "accept" | "decline" | "kick" if who.is_empty() => {
                format!("Whom? ?group {what} NAME.")
            }
            "invite" => {
                let all = h.people.iter().map(|p| p.no).filter(|n| *n != me).collect();
                match find(h, all) {
                    None => format!("There is no pilot \"{who}\" here."),
                    Some(p) if h.groups.invite(me, p, size) => {
                        let ask =
                            format!("{my_name} asks you into a group: ?group accept {my_name}.");
                        self.post(h, p, ask, out);
                        format!("{} is asked.", h.name(p))
                    }
                    Some(_) if mine.is_some() && !leads => "Only your group's leader asks.".into(),
                    Some(p) if mates.contains(&p) => format!("{} is in your group.", h.name(p)),
                    Some(_) => "Your group is full.".into(),
                }
            }
            "accept" => match find(h, h.groups.asked(&me).collect()) {
                Some(l) if h.groups.accept(me, l, size) => {
                    h.queue.remove(&me);
                    h.queue.remove(&l);
                    self.post(h, l, format!("{my_name} is in your group."), out);
                    format!("You are in {}'s group.", h.name(l))
                }
                Some(_) => "That group is full.".into(),
                None => "Nobody of that name asked you.".into(),
            },
            "decline" => match find(h, h.groups.asked(&me).collect()) {
                Some(l) if h.groups.decline(&me, &l) => {
                    let no = format!("{my_name} doesn't want to join your group.");
                    self.post(h, l, no, out);
                    "Declined.".into()
                }
                _ => "Nobody of that name asked you.".into(),
            },
            "leave" if mine.is_some() => {
                h.queue.remove(&me);
                h.groups.leave(&me);
                for m in others {
                    self.post(h, m, format!("{my_name} left your group."), out);
                }
                "You left the group.".into()
            }
            "kick" if leads => match find(h, others) {
                Some(p) => {
                    h.queue.remove(&p);
                    h.groups.leave(&p);
                    let text = format!("{my_name} took you out of the group.");
                    self.post(h, p, text, out);
                    format!("{} is out of your group.", h.name(p))
                }
                None => "Nobody of that name is in your group.".into(),
            },
            "disband" if leads => {
                h.queue.remove(&me);
                h.groups.disband(&me);
                for m in others {
                    self.post(h, m, format!("{my_name} disbanded the group."), out);
                }
                "The group is no more.".into()
            }
            "kick" | "disband" if mine.is_some() => "Only your group's leader can do that.".into(),
            "leave" | "kick" | "disband" => "You have no group.".into(),
            _ => "?group invite, accept, decline, leave, kick or disband; ?group alone lists it."
                .into(),
        };
        out.push(tell(id, text));
    }

    /// Ticks until bots fill up a match.
    fn wait_for_bots(&self, h: &Inner) -> u32 {
        if self.alone {
            return 0;
        }
        let waited = (h.queue.first_since()).map_or(0, |s| h.now.wrapping_sub(s));
        (self.rules.bots_after * 100).saturating_sub(waited)
    }

    // -------------------------------------------------------- the copies

    /// The first copy's part of each tick: matches for all of them.
    pub(super) fn make_matches(&mut self, world: &World, out: &mut Vec<Out>) {
        if self.arena != 0 {
            return;
        }
        if self.found.get().is_none() {
            // (Now, not when somebody waits for it.)
            let _ = self.spots(world);
        }
        let hall = self.hall.clone();
        let mut h = hall.lock();
        h.tick();
        if h.queue.is_empty() || h.arenas.iter().all(|a| !a.free) {
            return;
        }
        // (Two friends aren't to end up in two half-empty matches: while bots
        // play in one, others wait for full teams, or sub into it.)
        let bots =
            self.rules.bots && self.wait_for_bots(&h) == 0 && h.arenas.iter().all(|a| !a.bots);
        if !bots && h.queue.len() < 2 * self.rules.size as usize {
            return;
        }
        if let Err(e) = self.spots(world) {
            out.push(all(format!("No match can be played here: {e}.")));
            h.queue = Queue::default();
            return;
        }
        let mut rng = VieRng::new(VieRng::xorshift(world.tick ^ 0x7EA3_0F5B) as i32);
        let mut queue = std::mem::take(&mut h.queue);
        let strength = |no: &u32| h.rating(*no).points;
        let size = self.rules.size as usize;
        let teams = queue.make(size, bots.then_some(rating::START), &strength, &mut rng);
        h.queue = queue;
        let Some(teams) = teams else { return };
        // Where most of them are already.
        let who = teams.concat();
        let there = |a: usize| {
            let of = |no: &&u32| h.of(**no).and_then(|p| p.at).is_some_and(|x| x.0 == a);
            who.iter().filter(of).count()
        };
        let best = (0..h.arenas.len())
            .filter(|&a| h.arenas[a].free)
            .max_by_key(|&a| (there(a), std::cmp::Reverse(a)));
        let Some(a) = best else { return };
        for no in who {
            if h.of(no).and_then(|p| p.at).is_some_and(|x| x.0 != a) {
                let text = format!(
                    "Your match is in {}: you are on your way.",
                    h.arenas[a].name
                );
                h.mail(no, text);
                h.send(no, a, Want::Match);
            }
        }
        h.arenas[a].free = false;
        h.arenas[a].call = Some(teams);
    }

    /// What waits for people who are here: word from elsewhere, the way to
    /// another copy, and what they came here for.
    pub(super) fn errands(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        let hall = self.hall.clone();
        let mut came = Vec::new();
        {
            let h = &mut *hall.lock();
            for p in &mut h.people {
                let Some((a, id)) = p.at.filter(|a| a.0 == self.arena) else {
                    continue;
                };
                if !here(world, id) {
                    (p.at, p.sent) = (None, false);
                    continue;
                }
                out.extend(p.mail.drain(..).map(|t| tell(id, t)));
                match p.go {
                    Some((to, want)) if to == a => {
                        p.go = None;
                        came.push((id, want));
                    }
                    Some((to, _)) if !p.sent => {
                        p.sent = true;
                        out.push(Out::Go {
                            player: id,
                            arena: h.arenas[to].zone,
                        });
                    }
                    _ => {}
                }
            }
        }
        for (id, want) in came {
            match want {
                Want::Match => {}
                Want::Sub => self.sub(world, id, "", name, out),
                Want::Return => match self.left_seat(id) {
                    Some(i) => self.come_back(world, i, id, name, out),
                    None => out.push(tell(id, "Your seat is gone: the match is over.")),
                },
            }
        }
    }

    /// `?sub` or `?return` for a seat in another copy: he goes there. False:
    /// there is none.
    pub(super) fn elsewhere(
        &mut self,
        id: u16,
        want: Want,
        name: Name,
        out: &mut Vec<Out>,
    ) -> bool {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let who = name(id);
        let to = h.other(self.arena, |a| match want {
            Want::Return => a.waits.contains(&who),
            _ => a.open,
        });
        let Some(to) = to else { return false };
        let me = h.person(self.arena, id, &who);
        h.send(me, to, want);
        out.push(tell(id, format!("You go to {}.", h.arenas[to].name)));
        true
    }

    /// The others learn how it is here.
    pub(super) fn publish(&mut self) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let free = !self.on() && self.coming.is_none();
        let Some(s) = h.arenas.get_mut(self.arena) else {
            return;
        };
        let was = std::mem::replace(&mut s.free, free && s.call.is_none());
        if was != s.free || self.now.is_multiple_of(10) {
            drop(h);
            self.publish_now();
        }
    }

    pub(super) fn publish_now(&mut self) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let Some(s) = h.arenas.get_mut(self.arena) else {
            return;
        };
        let live = |s: &&Seat| self.phase != Phase::Free && !s.out_of_lives();
        let live: Vec<&Seat> = self.seats.iter().filter(live).collect();
        let over = matches!(self.phase, Phase::Over(_));
        s.bots = !over && live.iter().any(|s| matches!(s.holder, Holder::Bot(_)));
        s.open = self.phase == Phase::Playing
            && live
                .iter()
                .any(|s| s.next.is_none() && (matches!(s.holder, Holder::Bot(_)) || self.open(s)));
        s.plays = (live.iter().filter(|_| !over))
            .map(|s| s.owner_name.clone())
            .filter(|n| !n.is_empty())
            .collect();
        s.waits = (live.iter().filter(|s| !over && s.person().is_none()))
            .filter(|s| s.outs < self.rules.outs && !s.owner_name.is_empty())
            .map(|s| s.owner_name.clone())
            .collect();
    }

    /// No match is on: one begins as soon as those called are here.
    pub(super) fn free(&mut self, world: &mut World, name: Name, out: &mut Vec<Out>) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        if self.coming.is_none() {
            let call = h.arenas.get_mut(self.arena).and_then(|a| a.call.take());
            self.coming = call.map(|teams| Coming {
                teams: teams.map(|t| t.into_iter().map(|no| (no, h.name(no))).collect()),
                left: ARRIVE,
            });
        }
        let Some(c) = &mut self.coming else { return };
        let arena = self.arena;
        let there = |no: u32| {
            let at = h.of(no).and_then(|p| p.at).filter(|a| a.0 == arena);
            at.map(|a| a.1).filter(|id| here(world, *id))
        };
        let mut all_there = true;
        for (no, _) in c.teams.iter().flatten() {
            // (Who left the zone isn't waited for.)
            all_there &= there(*no).is_some() || h.of(*no).is_none();
        }
        c.left -= 1;
        if !all_there && c.left > 0 {
            return;
        }
        let teams = c.teams.clone();
        let missing: Vec<String> = (teams.iter().flatten())
            .filter(|(no, _)| there(*no).is_none())
            .map(|(_, n)| n.clone())
            .collect();
        let teams = teams.map(|t| {
            t.iter()
                .filter_map(|(no, _)| there(*no))
                .collect::<Vec<u16>>()
        });
        self.coming = None;
        drop(h);
        for n in &missing {
            out.push(all(format!("{n} didn't come to the match.")));
            self.bar(world, n, self.rules.left_wait);
        }
        if teams.concat().is_empty() {
            return;
        }
        if !missing.is_empty() && !self.rules.bots {
            out.push(all("The match was called off.".into()));
            return self.first_again(teams.concat());
        }
        let starts = match self.spots(world) {
            Ok(s) => s,
            Err(e) => return out.push(all(format!("No match can be played here: {e}."))),
        };
        let mut rng = VieRng::new(VieRng::xorshift(world.tick ^ 0x51AC_2B07) as i32);
        let pair = &starts.pairs[rng.next() as usize % starts.pairs.len()];
        // (Which team has which side is chance, too.)
        let side = rng.next() as usize & 1;
        let size = self.rules.size as usize;
        let places = [side, 1 - side]
            .map(|i| versus_spots::places(pair.spots[i], &pair.ground[i], size, &mut rng));
        self.seat_all(world, teams, places, name, out);
    }

    /// They are first in the line again.
    pub(super) fn first_again(&mut self, people: Vec<u16>) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let early = h.now.wrapping_sub(self.rules.bots_after * 100);
        for id in people {
            let Some(no) = h.at(self.arena, id).map(|p| p.no) else {
                continue;
            };
            // (A group as one, if it is whole still.)
            let who = self.whole(&h, no);
            h.queue.add(&who, early);
        }
    }

    /// He, or his group if he leads it and all may play.
    fn whole(&self, h: &Inner, no: u32) -> Vec<u32> {
        match h.groups.of(&no) {
            Some(g) if g.members.len() == self.rules.size as usize && g.members[0] != no => {
                Vec::new()
            }
            Some(g) if g.members.len() == self.rules.size as usize => g.members.clone(),
            _ => vec![no],
        }
    }

    /// After a match: who wants to play again waits again.
    pub(super) fn again(&mut self, world: &World, out: &mut Vec<Out>) {
        let hall = self.hall.clone();
        let mut h = hall.lock();
        for no in h.again.clone() {
            let at = h.of(no).and_then(|p| p.at).filter(|a| a.0 == self.arena);
            let Some(id) = at.map(|a| a.1).filter(|id| here(world, *id)) else {
                continue;
            };
            // (A group waits again when its leader does.)
            let who = self.whole(&h, no);
            let now = h.now;
            if h.queue.add(&who, now) {
                let text = "You wait for the next match. (?cancelnext stops that.)";
                out.push(tell(id, text));
            }
        }
        if h.queue.is_empty() {
            out.push(all("Type ?next to play another match.".into()));
        }
    }

    pub(super) fn clear_queue(&mut self) {
        self.hall.lock().queue = Queue::default();
    }

    /// Pilots who wait, as far as this computer knows.
    pub(super) fn queued(&self) -> usize {
        self.waiting.unwrap_or_else(|| self.hall.lock().queue.len())
    }

    // -------------------------------------------------------- ratings

    /// Player `id` has this rating by the zone's record book. (Who only came
    /// from another copy may have a newer one than the book.)
    pub fn rated(&mut self, id: u16, r: Rating) {
        if let Some(p) = self.hall.lock().at(self.arena, id) {
            p.rating.get_or_insert(r);
        }
    }

    /// `by` killed his enemy `dead`: if both are people, their ratings move.
    pub(super) fn rate(&mut self, world: &World, by: u16, dead: u16) {
        let person = |id| self.seats.iter().any(|s| s.person() == Some(id));
        if world.role == sim::remote::Role::Alone || !person(by) || !person(dead) {
            return;
        }
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let mut of = |id| h.at(self.arena, id).map(|p| p.rating.unwrap_or_default());
        let (Some(mut a), Some(mut b)) = (of(by), of(dead)) else {
            return;
        };
        let n = rating::worth(a, b);
        self.stats.rated(by, dead, n);
        (a.points, b.points) = (a.points + i64::from(n), b.points - i64::from(n));
        (a.seen, b.seen) = (a.seen + 1, b.seen + 1);
        for (id, r) in [(by, a), (dead, b)] {
            if let Some(p) = h.at(self.arena, id) {
                p.rating = Some(r);
            }
        }
    }

    pub(super) fn tell_rating(
        &self,
        world: &World,
        id: u16,
        who: &str,
        name: Name,
        out: &mut Vec<Out>,
    ) {
        if world.role == sim::remote::Role::Alone {
            return out.push(tell(id, "Ratings are kept where people play together."));
        }
        let mut h = self.hall.lock();
        let me = h.person(self.arena, id, &name(id));
        let who = who.to_lowercase();
        let all: Vec<u32> = h.people.iter().map(|p| p.no).collect();
        let of = match who.is_empty() {
            true => Some(me),
            false => find(&h, &all, &who),
        };
        out.push(tell(
            id,
            match of {
                Some(p) => {
                    let r = h.rating(p);
                    format!(
                        "{}'s rating is {}, after {} kills and deaths between people.",
                        h.name(p),
                        r.points,
                        r.seen
                    )
                }
                None => format!("There is no pilot \"{who}\" here."),
            },
        ));
    }

    // -------------------------------------------------- coming and going

    /// Player `id`, called `name`, came into the arena (over a network).
    pub fn came(&mut self, id: u16, name: &str) -> Vec<Out> {
        let his = |s: &&mut Seat| s.owner.is_none() && s.owner_name == name;
        if let Some(s) = self.seats.iter_mut().find(his) {
            s.owner = Some(id);
        }
        let hall = self.hall.clone();
        let mut h = hall.lock();
        let no = h.person(self.arena, id, name);
        if h.of(no).is_some_and(|p| p.go.is_some()) {
            return Vec::new();
        }
        if let Some(a) = h.other(self.arena, |a| a.waits.iter().any(|w| w == name)) {
            let text = format!("Your seat in {} waits: type ?return.", h.arenas[a].name);
            return vec![tell(id, text)];
        }
        match self.on() {
            true => Vec::new(), // (Told when he is benched.)
            false => vec![tell(id, self.welcome())],
        }
    }

    /// Whether he came here for something: he needn't be told what to do.
    pub(super) fn has_errand(&self, id: u16) -> bool {
        let mut h = self.hall.lock();
        h.at(self.arena, id).is_some_and(|p| p.go.is_some())
    }
}

/// Ticks until a pilot of that name may queue again.
fn must_wait(h: &Inner, who: &str) -> Option<u32> {
    let b = h.barred.iter().find(|b| b.0 == who)?;
    Some(b.1.wrapping_sub(h.now)).filter(|t| *t as i32 > 0)
}

/// Whose name is `who` (small letters), or begins so.
fn find(h: &Inner, all: &[u32], who: &str) -> Option<u32> {
    let named = |exact: bool| {
        all.iter().copied().find(|p| {
            let n = h.name(*p).to_lowercase();
            n == who || !exact && !who.is_empty() && n.starts_with(who)
        })
    };
    named(true).or_else(|| named(false))
}

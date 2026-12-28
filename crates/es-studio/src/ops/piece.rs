use super::edit::{Edit, Item, Result, fail};
use super::wire::{OutputSpan, Ref};
use es_model::studio::*;

pub(super) trait Piece: Item {
    fn at(&self) -> Ticks;
    fn at_mut(&mut self) -> &mut Ticks;
    fn fades_mut(&mut self) -> (&mut Ticks, &mut Ticks);
    fn length_in(&self, doc: &EditDocument) -> Ticks;
    fn room_for_fades(&self) -> Ticks;
}

pub(super) fn reach(path: &str, at: Ticks, first: Ticks, last: Ticks) -> Result<Ticks> {
    // A limit echoed in milliseconds can be a hair past the real one.
    let hair = Ticks::from_millis(1);
    if first <= last && first - hair < at && at < last + hair {
        return Ok(at.max(first).min(last));
    }
    let range = format!("use a time from {first} to {last}");
    fail(path, format!("{at} is out of reach; {range}"))
}

pub(super) fn fit_fades<P: Piece>(piece: &mut P) {
    let room = piece.room_for_fades();
    let (fade_in, fade_out) = piece.fades_mut();
    *fade_in = (*fade_in).min(room);
    *fade_out = (*fade_out).min(room - *fade_in);
}

/// Fades from before give way to a shorter piece and to each other; a given one must fit.
pub(super) fn set_fades<P: Piece>(
    piece: &mut P,
    (new_in, new_out): (Option<Ticks>, Option<Ticks>),
) -> Result<()> {
    fit_fades(piece);
    let room = piece.room_for_fades();
    let (fade_in, fade_out) = piece.fades_mut();
    if let Some(new) = new_in {
        let taken = new_out.map_or(*fade_out, |_| Ticks::ZERO);
        *fade_in = reach("fade_in", new, Ticks::ZERO, room - taken)?;
    }
    if let Some(new) = new_out {
        *fade_out = reach("fade_out", new, Ticks::ZERO, room - *fade_in)?;
    }
    Ok(())
}

pub(super) fn tell_place<P: Piece>(edit: &mut Edit, piece: &P) {
    let start = piece.at();
    let end = Ticks(start.0.saturating_add(piece.length_in(&edit.doc).0));
    edit.times.output = vec![OutputSpan { start, end }];
}

pub(super) fn put<P: Piece>(edit: &mut Edit, index: usize, piece: P) {
    tell_place(edit, &piece);
    edit.place = format!("{}[{index}]", P::LIST);
    P::all_mut(&mut edit.doc)[index] = piece;
}

pub(super) fn move_to<P: Piece>(edit: &mut Edit, id: &Ref<P::Id>, at: Ticks) -> Result<()> {
    let index = edit.find::<P>("id", id)?;
    let mut piece = P::all(&edit.doc)[index].clone();
    *piece.at_mut() = at;
    put(edit, index, piece);
    Ok(())
}

pub(super) fn trimmed(
    at: Ticks,
    length: Ticks,
    (start, end): (Option<Ticks>, Option<Ticks>),
) -> Result<(Ticks, Ticks)> {
    let stays = at + length;
    let last = match end {
        Some(_) => Ticks::MAX,
        None => (stays - MIN_CLIP).max(Ticks::ZERO),
    };
    let start = start.map(|start| reach("start", start, Ticks::ZERO, last));
    let start = start.transpose()?.unwrap_or(at);
    let end = end.map(|end| reach("end", end, start + MIN_CLIP, start + Ticks::MAX));
    Ok((start, end.transpose()?.unwrap_or(stays)))
}

pub(super) fn cut_of<P: Piece>(
    piece: &P,
    length: Ticks,
    (earliest, latest): (Ticks, Ticks),
    output_at: Ticks,
) -> Result<Ticks> {
    if latest < earliest {
        let message = format!("{} is {length} long, too short to divide", piece.id());
        let rule = format!("each half needs {}", earliest - piece.at());
        return fail("id", format!("{message}; {rule}"));
    }
    reach("output_at", output_at, earliest, latest)
}

pub(super) fn halves<P: Piece>(edit: &mut Edit, index: usize, mut first: P, mut second: P) -> P {
    *first.fades_mut().1 = Ticks::ZERO;
    *second.fades_mut().0 = Ticks::ZERO;
    fit_fades(&mut first);
    fit_fades(&mut second);
    put(edit, index, first);
    edit.times.output.clear();
    edit.times.output_at = Some(second.at());
    second
}

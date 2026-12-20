use std::sync::Arc;

use super::News;
use super::board::Board;
use super::landing::{Drag, Drawn, Landing};
use super::routing::{Job, Router};

#[derive(Debug, Clone, Default)]
pub struct Ground {
    pub turn: u64,
    pub board: Arc<Board>,
    pub wires: Arc<Vec<Drawn>>,
}

pub enum Ask {
    Ground(Ground),
    Drag(Drag),
    Routes(Job),
}

#[derive(Default)]
pub struct Planner {
    ground: Ground,
    drag: Option<Drag>,
    landing: Landing,
    router: Router,
}

impl Planner {
    pub fn answer(&mut self, asks: impl Iterator<Item = Ask>, mut post: impl FnMut(News)) {
        let mut job = None;
        for ask in asks {
            match ask {
                Ask::Ground(ground) => self.ground = ground,
                Ask::Drag(drag) => self.drag = Some(drag),
                Ask::Routes(latest) => job = Some(latest),
            }
        }
        if let Some(drag) = self.drag.as_ref().filter(|drag| drag.turn == self.ground.turn) {
            let landing = self.ground.board.land(drag, &self.ground.wires);
            if landing != self.landing {
                self.landing = landing.clone();
                post(News { landing: Some(landing), ..News::default() });
            }
        }
        if let Some(routes) = job.and_then(|job| self.router.answer(job)) {
            post(News { routes: Some(routes), ..News::default() });
        }
    }
}

#[cfg(test)]
mod tests {
    use iced::Point;

    use super::*;

    #[test]
    fn a_landing_is_told_only_when_it_changes() {
        let mut planner = Planner::default();
        let mut board = Board { snap_to_grid: true, ..Board::default() };
        board.node_positions.insert(1, Point::ORIGIN);
        let drag = |turn, x| Drag { turn, cards: [(1, Point::ORIGIN)].into(), pointer: Point::new(x, 0.0), ..Drag::default() };
        let mut told = |asks: Vec<Ask>| {
            let mut places = Vec::new();
            planner.answer(asks.into_iter(), |news| places.push(news.landing.unwrap().places[&1].x));
            places
        };
        let ground = Ground { turn: 1, board: Arc::new(board), ..Ground::default() };
        assert_eq!(told(vec![Ask::Ground(ground), Ask::Drag(drag(1, 500.0)), Ask::Drag(drag(1, 1.0))]), [0.0]);
        assert!(told(vec![Ask::Drag(drag(1, 2.0))]).is_empty());
        assert_eq!(told(vec![Ask::Drag(drag(1, 25.0))]), [24.0]);
        assert!(told(vec![Ask::Drag(drag(2, 500.0))]).is_empty());
    }
}

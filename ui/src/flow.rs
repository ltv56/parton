//! What a part of [`Theme::flowing`](crate::Theme::flowing) leaves behind on its way.

use parton::Spring;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_FILL_MODE_WINDING,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ROUNDED_RECT, ID2D1DCRenderTarget, ID2D1GeometrySink, ID2D1SolidColorBrush,
};
use windows::core::Result;

/// For the drop. Slower than the part in front of it.
pub(crate) const BEHIND: Spring = Spring {
    stiffness: 170.0,
    damping: 19.0,
};
/// How much lower the drop is, above and below.
pub(crate) const THINNER: f32 = 4.0;
/// How much of its height the drop loses when it is stretched far.
const STRETCHED: f32 = 0.4;
/// How thin the neck gets, as a part of the drop. It never breaks.
const NECK: f32 = 0.2;
/// How far from the corner of a square the curve of a round one is pulled.
const ROUND: f32 = 0.4477;

/// Fills `front` and the drop behind it as one shape. `behind` is where a part like the front one would be.
pub(crate) fn fill(
    front: &D2D1_ROUNDED_RECT,
    behind: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
    target: &ID2D1DCRenderTarget,
) -> Result<()> {
    let Some(drop) = Drop::new(front, behind) else {
        // SAFETY: the shape and the colour outlive the call, and the frame is open.
        unsafe { target.FillRoundedRectangle(front, brush) };
        return Ok(());
    };
    // SAFETY: the shapes and the colour outlive the calls, and the frame is open.
    unsafe {
        let shape = target.GetFactory()?.CreatePathGeometry()?;
        let sink = shape.Open()?;
        // where they cover each other it is still one shape
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        drop.add_to(&sink);
        sink.Close()?;
        target.FillRoundedRectangle(front, brush);
        target.FillGeometry(&shape, brush, None);
    }
    Ok(())
}

/// As if the front is on the right of it. `side` is -1 when it is not.
#[derive(Debug)]
struct Drop {
    side: f32,
    middle: f32,
    left: f32,
    right: f32,
    /// Half of its height. Its ends are round.
    half: f32,
    /// Where the neck starts, where it is thinnest, and where it ends.
    neck: (f32, f32, f32),
    /// Half of its height there.
    thin: f32,
    /// Half of the height of the front.
    front: f32,
}

impl Drop {
    /// None when it would be behind the front.
    fn new(front: &D2D1_ROUNDED_RECT, behind: D2D_RECT_F) -> Option<Self> {
        let rect = front.rect;
        let side = if behind.left + behind.right < rect.left + rect.right {
            1.0
        } else {
            -1.0
        };
        let turned = |rect: D2D_RECT_F| {
            let (one, other) = (rect.left * side, rect.right * side);
            (one.min(other), one.max(other))
        };
        let (near, _) = turned(rect);
        let (left, right) = turned(behind);
        let height = (rect.bottom - rect.top) / 2.0;
        // it does not stay further behind than the neck can reach
        let longest = height;
        let late = (near - longest - right).max(0.0);
        let (left, right) = (left + late, right + late);
        if height <= THINNER || left >= near {
            return None;
        }
        let far = ((near - left) / (4.0 * height)).min(1.0);
        let half = (height - THINNER) * (1.0 - STRETCHED * far);
        let gap = (near - right).max(0.0);
        let start = (near - 1.5 * height).min(right - half).max(left + half);
        let end = near + front.radiusX;
        // without a gap it only gets wider
        let thinnest = start + (end - start) / 2.0 * gap / longest;
        Some(Self {
            side,
            middle: (rect.top + rect.bottom) / 2.0,
            left,
            right,
            half,
            neck: (start, thinnest, end),
            thin: half * (1.0 - (1.0 - NECK) * gap / longest),
            front: height,
        })
    }

    fn add_to(&self, sink: &ID2D1GeometrySink) {
        let Self {
            left,
            right,
            half,
            thin,
            front,
            ..
        } = *self;
        let at = |x: f32, y: f32| Vector2::new(x * self.side, self.middle + y);
        let curve = |one: (f32, f32), two: (f32, f32), to: (f32, f32)| D2D1_BEZIER_SEGMENT {
            point1: at(one.0, one.1),
            point2: at(two.0, two.1),
            point3: at(to.0, to.1),
        };
        let radius = half;
        let pull = radius * ROUND;
        // SAFETY: the sink is open, and gets whole figures.
        unsafe {
            sink.BeginFigure(at(left + radius, -half), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(at(right - radius, -half));
            sink.AddBezier(&curve(
                (right - pull, -half),
                (right, -half + pull),
                (right, 0.0),
            ));
            sink.AddBezier(&curve(
                (right, half - pull),
                (right - pull, half),
                (right - radius, half),
            ));
            sink.AddLine(at(left + radius, half));
            sink.AddBezier(&curve(
                (left + pull, half),
                (left, half - pull),
                (left, 0.0),
            ));
            sink.AddBezier(&curve(
                (left, -half + pull),
                (left + pull, -half),
                (left + radius, -half),
            ));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);

            let (start, middle, end) = self.neck;
            let half_way = |from: f32, to: f32| (from + to) / 2.0;
            let (first, last) = (half_way(start, middle), half_way(middle, end));
            sink.BeginFigure(at(start, -half), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&curve((first, -half), (first, -thin), (middle, -thin)));
            sink.AddBezier(&curve((last, -thin), (last, -front), (end, -front)));
            sink.AddLine(at(end, front));
            sink.AddBezier(&curve((last, front), (last, thin), (middle, thin)));
            sink.AddBezier(&curve((first, thin), (first, half), (start, half)));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f32, right: f32) -> D2D_RECT_F {
        D2D_RECT_F {
            left,
            top: 0.0,
            right,
            bottom: 30.0,
        }
    }

    fn drop(behind: (f32, f32)) -> Option<Drop> {
        let front = D2D1_ROUNDED_RECT {
            rect: rect(100.0, 150.0),
            radiusX: 11.0,
            radiusY: 11.0,
        };
        Drop::new(&front, rect(behind.0, behind.1))
    }

    #[test]
    fn it_is_only_there_when_it_can_be_seen() {
        assert!(drop((100.0, 150.0)).is_none());
        assert!(drop((102.0, 148.0)).is_none());
        assert!(drop((95.0, 145.0)).is_some());
        assert!(drop((105.0, 155.0)).is_some());
    }

    #[test]
    fn the_neck_gets_thinner_and_never_breaks() {
        let part = |left| {
            let drop = drop((left, left + 50.0)).unwrap();
            drop.thin / drop.half
        };
        assert_eq!(part(80.0), 1.0);
        assert!(part(40.0) < 1.0);
        assert!(part(38.0) < part(40.0));
        assert!((part(-500.0) - NECK).abs() < 0.01);
        // so far behind, it is pulled along
        assert_eq!(drop((-500.0, -450.0)).unwrap().right, 85.0);
    }

    #[test]
    fn it_gets_smaller_the_further_it_is_stretched() {
        let half = |left| drop((left, 140.0)).unwrap().half;
        assert!(half(99.9) > 10.9);
        assert!(half(70.0) < half(90.0));
        assert_eq!(half(40.0), 11.0 * (1.0 - STRETCHED));
        assert_eq!(half(20.0), half(40.0));
    }

    #[test]
    fn it_is_the_same_on_the_other_side() {
        let (one, other) = (drop((60.0, 95.0)).unwrap(), drop((155.0, 190.0)).unwrap());
        assert_eq!((one.side, other.side), (1.0, -1.0));
        assert_eq!(one.thin, other.thin);
        assert_eq!((one.left, one.right), (60.0, 95.0));
        assert_eq!((other.left, other.right), (-190.0, -155.0));
    }
}

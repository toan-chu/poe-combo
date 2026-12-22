use super::*;
#[test]
fn the_first_screen_shows_four_boxes_and_the_title_of_the_fifth() {
    for (width, height, left, group) in [
        (920.0, 600.0, 300.0, 420.0),
        (1040.0, 700.0, 332.64, 436.0),
        (1500.0, 950.0, 420.0, 686.0),
    ] {
        let area = Rect::from_min_max(pos2(16.0, 204.0), pos2(width - 16.0, height - 16.0));
        let at = bento(area, 142.0, 200.0);
        assert!((at.total.width() - left).abs() < 0.1 && at.total.width() == at.chart.width());
        assert_eq!(
            (at.list.height(), at.rate.bottom()),
            (group, at.list.bottom())
        );
        assert_eq!(
            (
                at.chart.top() - at.total.bottom(),
                at.rate.top() - at.chart.bottom(),
                at.list.left() - at.total.right()
            ),
            (8.0, 8.0, 8.0)
        );
        assert_eq!(
            (at.sale.top(), at.sale.width()),
            (at.list.bottom() + 8.0, area.width())
        );
        assert!(at.chart.height() >= 170.0);
    }
}

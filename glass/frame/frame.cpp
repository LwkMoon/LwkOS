#include "frame.h"

#include <KDecoration3/DecorationSettings>
#include <KDecoration3/ScaleHelpers>
#include <KPluginFactory>

#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QSettings>
#include <QStandardPaths>

#include <algorithm>
#include <cmath>

K_PLUGIN_FACTORY_WITH_JSON(LwkFrameFactory, "frame.json", registerPlugin<Lwk::Frame>();)

namespace Lwk
{

using KDecoration3::DecorationButtonGroup;
using KDecoration3::DecorationButtonType;

constexpr qreal Bar = 34;
constexpr qreal Round = 11;
constexpr qreal Disc = 14;
constexpr qreal Gap = 8;
constexpr qreal Side = 13;
constexpr int Reach = 44;

const QColor Page(0x0b, 0x0a, 0x09);
const QColor Card(0x16, 0x14, 0x12);
const QColor Line(0x2c, 0x27, 0x20);
// These three can be picked. LwkShell leaves them in the folder of the session.
QColor Gold(0xe9, 0xa2, 0x3d);
QColor Amber(0xf4, 0xc8, 0x77);
QColor Cream(0xff, 0xe3, 0xb0);
const QColor Dim(0x9c, 0x9c, 0xa3);

static void dress()
{
    const QSettings look(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + QStringLiteral("/lwkos/look.ini"), QSettings::IniFormat);
    const auto read = [&look](const QString &name, QColor &color) {
        const QColor picked(QLatin1Char('#') + look.value(name).toString());
        if (picked.isValid()) {
            color = picked;
        }
    };
    read(QStringLiteral("gold"), Gold);
    read(QStringLiteral("amber"), Amber);
    read(QStringLiteral("cream"), Cream);
}

Frame::Frame(QObject *parent, const QVariantList &args)
    : Decoration(parent, args)
{
}

bool Frame::init()
{
    const auto make = [this](DecorationButtonType type, KDecoration3::Decoration *, QObject *parent) -> KDecoration3::DecorationButton * {
        return new Button(type, this, parent);
    };
    m_left = new DecorationButtonGroup(DecorationButtonGroup::Position::Left, this, make);
    m_right = new DecorationButtonGroup(DecorationButtonGroup::Position::Right, this, make);

    const auto w = window();
    const auto again = [this] {
        fit();
        place();
        update();
    };
    connect(w, &KDecoration3::DecoratedWindow::widthChanged, this, again);
    connect(w, &KDecoration3::DecoratedWindow::maximizedChanged, this, again);
    connect(w, &KDecoration3::DecoratedWindow::nextScaleChanged, this, again);
    connect(w, &KDecoration3::DecoratedWindow::captionChanged, this, [this] {
        update(titleBar());
    });
    connect(w, &KDecoration3::DecoratedWindow::activeChanged, this, [this] {
        shade();
        update();
    });
    dress();
    const auto s = settings();
    connect(s.get(), &KDecoration3::DecorationSettings::reconfigured, this, [this] {
        dress();
        shade();
        update();
    });
    connect(s.get(), &KDecoration3::DecorationSettings::decorationButtonsLeftChanged, this, again, Qt::QueuedConnection);
    connect(s.get(), &KDecoration3::DecorationSettings::decorationButtonsRightChanged, this, again, Qt::QueuedConnection);

    fit();
    place();
    shade();
    return true;
}

void Frame::fit()
{
    const bool full = window()->isMaximized();
    const qreal scale = window()->nextScale();
    const qreal rim = full ? 0 : KDecoration3::snapToPixelGrid(1, scale);
    setBorders(QMarginsF(rim, KDecoration3::snapToPixelGrid(Bar, scale), rim, rim));
    // Easy to grab, though the rim is thin.
    setResizeOnlyBorders(full ? QMarginsF() : QMarginsF(8, 0, 8, 8));
    setOpaque(full);
}

void Frame::place()
{
    setTitleBar(QRectF(0, 0, size().width(), borderTop()));
    for (auto *group : {m_left, m_right}) {
        group->setSpacing(0);
        for (auto *button : group->buttons()) {
            // The gaps react as well, so nobody misses a button.
            button->setGeometry(QRectF(0, 0, Disc + Gap, borderTop()));
        }
    }
    m_left->setPos(QPointF(Side - Gap / 2, 0));
    m_right->setPos(QPointF(size().width() - m_right->geometry().width() - Side + Gap / 2, 0));
}

bool Frame::touched() const
{
    for (const auto *group : {m_left, m_right}) {
        for (const auto *button : group->buttons()) {
            if (button->isHovered()) {
                return true;
            }
        }
    }
    return false;
}

void Frame::updateButtons()
{
    for (auto *group : {m_left, m_right}) {
        if (group) {
            update(group->geometry());
        }
    }
}

void Frame::paint(QPainter *painter, const QRectF &area)
{
    const bool active = window()->isActive();
    const qreal round = window()->isMaximized() ? 0 : Round;
    const QRectF all = rect();

    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    // Round at the top only. The app itself reaches into the lower corners.
    QPainterPath shape;
    shape.setFillRule(Qt::WindingFill);
    shape.addRoundedRect(all, round, round);
    shape.addRect(all.adjusted(0, borderTop(), 0, 0));
    painter->fillPath(shape, active ? Card : Page);
    if (round > 0) {
        QColor rim = active ? Amber : Line;
        rim.setAlphaF(active ? 0.5 : 1);
        QPainterPath edge;
        const QRectF r = all.adjusted(0.5, 0.5, -0.5, -0.5);
        edge.moveTo(r.bottomLeft());
        edge.lineTo(r.left(), r.top() + round);
        edge.arcTo(QRectF(r.left(), r.top(), 2 * round, 2 * round), 180, -90);
        edge.arcTo(QRectF(r.right() - 2 * round, r.top(), 2 * round, 2 * round), 90, -90);
        edge.lineTo(r.bottomRight());
        edge.closeSubpath();
        painter->setPen(QPen(rim, 1));
        painter->setBrush(Qt::NoBrush);
        painter->drawPath(edge);
    }

    QFont font(QStringLiteral("IBM Plex Sans"));
    font.setPixelSize(13);
    font.setWeight(QFont::Medium);
    painter->setFont(font);
    painter->setPen(active ? Cream : Dim);
    // In the middle of the bar, as long as the buttons leave room for it.
    const qreal used = std::max(m_left->geometry().right(), all.width() - m_right->geometry().left()) + 12;
    const QRectF room(used, 0, std::max<qreal>(0, all.width() - 2 * used), borderTop());
    const QString text = painter->fontMetrics().elidedText(window()->caption(), Qt::ElideRight, int(room.width()));
    painter->drawText(room, Qt::AlignCenter | Qt::TextSingleLine, text);
    painter->restore();

    m_left->paint(painter, area);
    m_right->paint(painter, area);
}

/// How much of a soft light is left at a distance from the edge.
static qreal fade(qreal distance, qreal reach)
{
    const qreal t = std::clamp(1 - distance / reach, 0.0, 1.0);
    return t * t;
}

void Frame::shade()
{
    static std::shared_ptr<KDecoration3::DecorationShadow> made[2];
    static QColor light;
    const int on = window()->isActive() ? 1 : 0;
    if (light != Gold) {
        made[0].reset();
        made[1].reset();
        light = Gold;
    }
    if (!made[on]) {
        const int middle = 2 * int(Round) + 2;
        const int side = 2 * Reach + middle;
        QImage image(side, side, QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        const qreal half = middle / 2.0;
        for (int y = 0; y < side; y++) {
            for (int x = 0; x < side; x++) {
                const auto far = [&](qreal lower) {
                    const qreal dx = std::abs(x + 0.5 - side / 2.0) - half + Round;
                    const qreal dy = std::abs(y + 0.5 - lower - side / 2.0) - half + Round;
                    return std::hypot(std::max(dx, 0.0), std::max(dy, 0.0)) - Round;
                };
                // Black below, and a little gold around the one in use.
                const qreal black = 0.55 * fade(std::max(far(8), 0.0), Reach - 8);
                const qreal gold = on ? 0.30 * fade(std::max(far(0), 0.0), 15) : 0;
                const qreal alpha = gold + black * (1 - gold);
                const auto part = [&](int c) {
                    return int(std::lround(c * gold));
                };
                image.setPixel(x, y, qRgba(part(Gold.red()), part(Gold.green()), part(Gold.blue()), int(std::lround(255 * alpha))));
            }
        }
        made[on] = std::make_shared<KDecoration3::DecorationShadow>();
        made[on]->setPadding(QMarginsF(Reach, Reach, Reach, Reach));
        made[on]->setInnerShadowRect(QRectF(side / 2.0 - 1, side / 2.0 - 1, 2, 2));
        made[on]->setShadow(image);
    }
    setShadow(made[on]);
}

Button::Button(DecorationButtonType type, Frame *frame, QObject *parent)
    : DecorationButton(type, frame, parent)
    , m_frame(frame)
{
    connect(this, &DecorationButton::hoveredChanged, frame, &Frame::updateButtons);
}

void Button::paint(QPainter *painter, const QRectF &)
{
    if (!isVisible()) {
        return;
    }
    const auto kind = type();
    const bool known = kind == DecorationButtonType::Close || kind == DecorationButtonType::Minimize || kind == DecorationButtonType::Maximize;
    if (!known) {
        return;
    }
    const bool signs = m_frame->touched();
    QColor disc = kind == DecorationButtonType::Close ? Gold : kind == DecorationButtonType::Minimize ? Amber : Cream;
    if (!isEnabled() || (!m_frame->window()->isActive() && !signs)) {
        disc = Line.lighter(140);
    } else if (isPressed()) {
        disc = disc.darker(125);
    } else if (isHovered()) {
        disc = disc.lighter(108);
    }
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    painter->translate(geometry().center());
    painter->setPen(Qt::NoPen);
    painter->setBrush(disc);
    painter->drawEllipse(QPointF(0, 0), Disc / 2, Disc / 2);
    if (signs && isEnabled()) {
        painter->setPen(QPen(QColor(0x2a, 0x18, 0x02), 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        painter->setBrush(Qt::NoBrush);
        if (kind == DecorationButtonType::Close) {
            painter->drawLine(QPointF(-2.5, -2.5), QPointF(2.5, 2.5));
            painter->drawLine(QPointF(2.5, -2.5), QPointF(-2.5, 2.5));
        } else if (kind == DecorationButtonType::Minimize) {
            painter->drawLine(QPointF(-3.2, 0), QPointF(3.2, 0));
        } else {
            painter->drawLine(QPointF(-3.2, 0), QPointF(3.2, 0));
            if (!isChecked()) {
                painter->drawLine(QPointF(0, -3.2), QPointF(0, 3.2));
            }
        }
    }
    painter->restore();
}

}

#include "frame.moc"
#include "moc_frame.cpp"

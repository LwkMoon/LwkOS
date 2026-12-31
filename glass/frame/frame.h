// The frame of every window: a dark bar, round gold buttons, a thin rim.
#pragma once

#include <KDecoration3/DecoratedWindow>
#include <KDecoration3/Decoration>
#include <KDecoration3/DecorationButton>
#include <KDecoration3/DecorationButtonGroup>
#include <KDecoration3/DecorationShadow>

#include <memory>

namespace Lwk
{

class Frame : public KDecoration3::Decoration
{
    Q_OBJECT

public:
    explicit Frame(QObject *parent = nullptr, const QVariantList &args = {});

    bool init() override;
    void paint(QPainter *painter, const QRectF &area) override;

    /// The cursor is on one of the buttons, so all show their signs.
    bool touched() const;
    void updateButtons();

private:
    void fit();
    void place();
    void shade();

    KDecoration3::DecorationButtonGroup *m_left = nullptr;
    KDecoration3::DecorationButtonGroup *m_right = nullptr;
};

class Button : public KDecoration3::DecorationButton
{
    Q_OBJECT

public:
    Button(KDecoration3::DecorationButtonType type, Frame *frame, QObject *parent);

    void paint(QPainter *painter, const QRectF &area) override;

private:
    Frame *m_frame;
};

}

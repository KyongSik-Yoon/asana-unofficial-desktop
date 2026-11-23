//! 오른쪽 태스크 상세 패널.

use crate::dates;
use crate::icons::Icon;
use crate::ipc::TaskDetail;
use crate::list;
use crate::theme::{self, ty};
use crate::widgets::{self, ellipsize, icon_button, row_style, t};
use crate::{App, Message};
use iced::widget::{button, column, container, row, scrollable, space, text_editor, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow};

pub fn view<'a>(app: &'a App, gid: &'a str) -> Element<'a, Message> {
    let pal = app.pal;
    let detail = app.details.get(gid);
    let completed = detail.map(|d| d.row.completed).unwrap_or(false);
    let permalink = detail.map(|d| d.permalink_url.clone()).unwrap_or_default();

    // 툴바: [완료로 표시] ...... 좋아요 첨부 하위작업 링크 확장 더보기 닫기
    let (mc_icon, mc_color, mc_label, mc_bg, mc_border) = if completed {
        (Icon::CheckCircleFilled, pal.success_text, app.s.completed, pal.success_bg, pal.success_icon)
    } else {
        (Icon::CheckCircle, pal.text_weak, app.s.mark_complete, pal.btn2_bg, pal.btn2_border)
    };
    let mark = button(row![mc_icon.view(16.0, mc_color), t(mc_label, ty::BODY, mc_color, theme::regular())].spacing(6).align_y(Alignment::Center))
        .on_press(Message::ToggleComplete(gid.to_string(), !completed))
        .padding([4, 8])
        .style(move |_, status| button::Style {
            background: Some(Background::Color(if matches!(status, button::Status::Hovered) && !completed { pal.btn2_hover } else { mc_bg })),
            text_color: mc_color,
            border: Border { radius: 6.0.into(), width: 1.0, color: mc_border },
            shadow: Shadow::default(),
            snap: true,
        });
    let open = Message::OpenUrl(permalink.clone());
    let toolbar = row![
        mark,
        space::horizontal(),
        icon_button(pal, Icon::Like, 16.0, 28.0, Message::Noop),
        icon_button(pal, Icon::Attach, 16.0, 28.0, open.clone()),
        icon_button(pal, Icon::Subtask, 16.0, 28.0, Message::Noop),
        icon_button(pal, Icon::Link, 16.0, 28.0, open.clone()),
        icon_button(pal, Icon::Expand, 16.0, 28.0, open.clone()),
        icon_button(pal, Icon::More, 16.0, 28.0, Message::Noop),
        icon_button(pal, Icon::ClosePane, 16.0, 28.0, Message::ClosePane),
    ]
    .spacing(4)
    .padding([0, 24])
    .height(Length::Fixed(56.0))
    .align_y(Alignment::Center);

    let body: Element<Message> = match detail {
        Some(d) => body(app, d),
        None => container(t(app.s.loading, ty::BODY, pal.text_weak, theme::regular())).center(Length::Fill).into(),
    };

    column![toolbar, widgets::divider(pal.border), body, composer(app, detail)]
        .height(Length::Fill)
        .into()
}

fn field<'a>(app: &'a App, label: &'a str, value: Element<'a, Message>) -> Element<'a, Message> {
    row![
        container(t(label, ty::SMALL, app.pal.text_weak, theme::regular())).width(Length::Fixed(120.0)),
        value,
    ]
    .align_y(Alignment::Center)
    .height(Length::Fixed(36.0))
    .into()
}

fn weak<'a>(app: &'a App, s: &'a str) -> Element<'a, Message> {
    t(s, ty::BODY, app.pal.text_weak, theme::regular()).into()
}

fn body<'a>(app: &'a App, d: &'a TaskDetail) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let draft = app.draft.as_ref().filter(|x| x.gid == d.row.gid);

    let title: Element<Message> = match draft {
        Some(dr) => text_input("", &dr.title)
            .on_input(Message::TitleEdited)
            .on_submit(Message::FlushDraft)
            .size(24)
            .font(theme::semibold())
            .padding([2, 6])
            .style(move |_, status| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border {
                    radius: 6.0.into(),
                    width: 1.0,
                    color: match status {
                        text_input::Status::Hovered => pal.border_hover,
                        text_input::Status::Focused { .. } => pal.border_hover,
                        _ => Color::TRANSPARENT,
                    },
                },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => t(d.row.name.as_str(), ty::H4, pal.text, theme::semibold()).into(),
    };

    let assignee: Element<Message> = match &d.row.assignee {
        Some(a) => row![app.avatar(&a.gid, &a.name, a.photo.as_deref(), 24.0), t(a.name.as_str(), ty::BODY, pal.text, theme::regular())]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        None => row![app.empty_avatar(24.0), weak(app, s.no_assignee)].spacing(8).align_y(Alignment::Center).into(),
    };

    let due: Element<Message> = match d.row.due_on.as_deref().or(d.row.due_at.as_deref()) {
        Some(due) => row![
            container(Icon::Calendar.view(14.0, pal.icon)).center(Length::Fixed(24.0)).style(move |_| container::Style {
                border: Border { radius: 12.0.into(), width: 1.0, color: pal.border_hover },
                ..Default::default()
            }),
            list::due_text(app, Some(due)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
        None => row![
            container(Icon::Calendar.view(14.0, pal.icon)).center(Length::Fixed(24.0)).style(move |_| container::Style {
                border: Border { radius: 12.0.into(), width: 1.0, color: pal.border_hover },
                ..Default::default()
            }),
            weak(app, s.no_due),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
    };

    let mut projects = column![].spacing(4);
    if d.memberships.is_empty() {
        projects = projects.push(weak(app, "—"));
    }
    for m in &d.memberships {
        let mut r = row![
            widgets::swatch(m.project.color.as_deref(), 12.0, 3.0),
            button(t(ellipsize(&m.project.name, 36), ty::BODY, pal.text, theme::regular()))
                .on_press(Message::Navigate(crate::Page::Project { gid: m.project.gid.clone(), name: m.project.name.clone() }))
                .padding(0)
                .style(row_style(Color::TRANSPARENT, None)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Some(sec) = &m.section {
            r = r.push(
                row![t(ellipsize(&sec.name, 24), ty::SMALL, pal.text_weak, theme::regular()), Icon::ChevronDown.view(12.0, pal.icon)]
                    .spacing(2)
                    .align_y(Alignment::Center),
            );
        }
        projects = projects.push(r);
    }

    let mut fields = column![
        field(app, s.assignee, assignee),
        field(app, s.due_date, due),
        row![container(t(s.col_projects, ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fixed(120.0)).padding(Padding { top: 9.0, ..Padding::ZERO }), projects.padding([8, 0])],
        field(
            app,
            s.dependencies,
            if d.dependencies.is_empty() {
                weak(app, s.add_dependencies)
            } else {
                column(d.dependencies.iter().map(|x| t(ellipsize(&x.name, 50), ty::BODY, pal.text, theme::regular()).into())).into()
            },
        ),
    ];
    let visible_fields: Vec<_> = d.custom_fields.iter().collect();
    if !visible_fields.is_empty() {
        let mut box_ = column![].spacing(0);
        for f in visible_fields {
            let val = f.display_value.clone().unwrap_or_default();
            let value: Element<Message> = match (&f.enum_color, val.is_empty()) {
                (_, true) => weak(app, "—"),
                (Some(c), false) => widgets::project_chip(pal, &val, Some(c.as_str())),
                (None, false) => t(ellipsize(&val, 40), ty::BODY, pal.text, theme::regular()).into(),
            };
            box_ = box_.push(
                row![container(t(ellipsize(&f.name, 18), ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fixed(160.0)), value]
                    .align_y(Alignment::Center)
                    .height(Length::Fixed(36.0))
                    .padding([0, 12]),
            );
            box_ = box_.push(widgets::divider(pal.border));
        }
        fields = fields.push(
            row![
                container(t(s.fields, ty::SMALL, pal.text_weak, theme::regular())).width(Length::Fixed(120.0)).padding(Padding { top: 10.0, ..Padding::ZERO }),
                container(box_).width(Length::Fill).style(move |_| container::Style {
                    border: Border { radius: 6.0.into(), width: 1.0, color: pal.border },
                    ..Default::default()
                }),
            ]
            .padding(Padding { top: 4.0, ..Padding::ZERO }),
        );
    }

    let notes: Element<Message> = match draft {
        Some(dr) if dr.notes_locked => column![
            t(d.notes.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
            button(row![Icon::Open.view(12.0, pal.primary_text), t(s.rich_notes_hint, ty::SMALL, pal.primary_text, theme::regular())].spacing(4).align_y(Alignment::Center))
                .on_press(Message::OpenUrl(d.permalink_url.clone()))
                .padding(0)
                .style(row_style(Color::TRANSPARENT, None)),
        ]
        .spacing(8)
        .into(),
        Some(dr) => text_editor(&dr.notes)
            .placeholder(s.description_ph)
            .on_action(Message::NotesAction)
            .size(14)
            .font(theme::regular())
            .padding(8)
            .height(Length::Shrink)
            .min_height(80)
            .style(move |_, status| text_editor::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: Border {
                    radius: 6.0.into(),
                    width: 1.0,
                    color: match status {
                        text_editor::Status::Hovered | text_editor::Status::Focused { .. } => pal.border_hover,
                        _ => Color::TRANSPARENT,
                    },
                },
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            })
            .into(),
        None => t(d.notes.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word).into(),
    };

    let mut subtasks = column![t(s.subtasks, ty::LARGE, pal.text, theme::semibold())].spacing(4);
    for st in &d.subtasks {
        let done = st.completed;
        subtasks = subtasks.push(
            column![
                button(
                    row![
                        button((if done { Icon::CheckCircleFilled } else { Icon::CheckCircle }).view(16.0, if done { pal.success_icon } else { pal.icon }))
                            .on_press(Message::ToggleComplete(st.gid.clone(), !done))
                            .padding(0)
                            .style(row_style(Color::TRANSPARENT, None)),
                        t(ellipsize(&st.name, 70), ty::BODY, if done { pal.text_weak } else { pal.text }, theme::regular()),
                        space::horizontal(),
                        list::due_text(app, st.due_on.as_deref()),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .height(Length::Fixed(36.0)),
                )
                .on_press(Message::OpenTask(st.gid.clone()))
                .width(Length::Fill)
                .padding([0, 4])
                .style(row_style(pal.bg_hover, None)),
                widgets::divider(pal.border),
            ],
        );
    }
    subtasks = subtasks.push(
        button(row![Icon::Plus.view(14.0, pal.text_weak), t(s.add_subtask, ty::BODY, pal.text_weak, theme::regular())].spacing(6).align_y(Alignment::Center))
            .on_press(Message::OpenUrl(d.permalink_url.clone()))
            .padding([4, 8])
            .style(widgets::secondary_style(pal)),
    );

    let mut activity = column![
        row![
            t(s.comments, ty::BODY, pal.text, theme::medium()),
            t(s.all_activity, ty::BODY, pal.text_weak, theme::regular()),
        ]
        .spacing(16),
    ]
    .spacing(16);
    if let Some(c) = &d.created_by {
        activity = activity.push(system_line(app, &c.name, if app.lang == crate::i18n::Lang::Ko { "님이 이 작업을 생성했습니다" } else { "created this task" }, &d.created_at));
    }
    for st in &d.stories {
        let who = st.created_by.as_ref();
        let name = who.map(|u| u.name.as_str()).unwrap_or("");
        if st.kind == "comment" {
            activity = activity.push(
                row![
                    match who {
                        Some(u) => app.avatar(&u.gid, &u.name, u.photo.as_deref(), 32.0),
                        None => app.empty_avatar(32.0),
                    },
                    column![
                        row![t(name, ty::BODY, pal.text, theme::semibold()), t(dates::relative_time(&st.created_at, app.lang), ty::SMALL, pal.text_weak, theme::regular())]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        t(st.text.as_str(), ty::BODY_LOOSE, pal.text, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
                    ]
                    .spacing(4),
                ]
                .spacing(12),
            );
        } else {
            activity = activity.push(system_line(app, name, &st.text, &st.created_at));
        }
    }

    let content = column![
        title,
        fields.spacing(0),
        column![t(s.description, ty::LARGE, pal.text, theme::semibold()), notes].spacing(8),
        subtasks,
        widgets::divider(pal.border),
        activity,
    ]
    .spacing(20)
    .padding(Padding { top: 16.0, left: 24.0, right: 24.0, bottom: 32.0 });

    scrollable(content).height(Length::Fill).direction(crate::shell::thin_scrollbar()).style(crate::shell::scroll_style(app.pal)).into()
}

fn system_line<'a>(app: &'a App, who: &str, what: &str, at: &str) -> Element<'a, Message> {
    let pal = app.pal;
    // 시스템 스토리 text 는 행위자 이름으로 시작하는 경우가 있다("Sam changed ...").
    let line = if !who.is_empty() && what.starts_with(who) {
        what.to_string()
    } else {
        let sep = if app.lang == crate::i18n::Lang::Ko && what.starts_with('님') { "" } else { " " };
        format!("{who}{sep}{what}")
    };
    row![
        t(line, ty::SMALL, pal.text_weak, theme::regular()).wrapping(iced::widget::text::Wrapping::Word),
        t(format!(" · {}", dates::relative_time(at, app.lang)), ty::SMALL, pal.text_weak, theme::regular()),
    ]
    .padding(Padding { left: 44.0, ..Padding::ZERO })
    .into()
}

fn composer<'a>(app: &'a App, detail: Option<&'a TaskDetail>) -> Element<'a, Message> {
    let pal = app.pal;
    let s = app.s;
    let comment = app.draft.as_ref().map(|d| d.comment.as_str()).unwrap_or("");
    let me = app.me.as_ref();
    let input = row![
        match me {
            Some(m) => app.avatar(&m.gid, &m.name, m.photo.as_deref(), 28.0),
            None => app.empty_avatar(28.0),
        },
        text_input(s.add_comment, comment)
            .on_input(Message::CommentEdited)
            .on_submit(Message::CommentSubmit)
            .size(14)
            .font(theme::regular())
            .padding([8, 12])
            .style(move |_, status| text_input::Style {
                background: Background::Color(pal.bg),
                border: Border {
                    radius: 6.0.into(),
                    width: 1.0,
                    color: if matches!(status, text_input::Status::Focused { .. }) { pal.border_hover } else { pal.border_strong },
                },
                icon: pal.icon,
                placeholder: pal.text_disabled,
                value: pal.text,
                selection: pal.selected_bg,
            }),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let mut followers = row![t(s.collaborators, ty::SMALL, pal.text_weak, theme::regular())].spacing(4).align_y(Alignment::Center);
    if let Some(d) = detail {
        for f in d.row.followers.iter().take(8) {
            followers = followers.push(app.avatar(&f.gid, &f.name, f.photo.as_deref(), 24.0));
        }
    }
    followers = followers.push(
        container(Icon::Plus.view(12.0, pal.icon)).center(Length::Fixed(24.0)).style(move |_| container::Style {
            border: Border { radius: 12.0.into(), width: 1.0, color: pal.border_hover },
            ..Default::default()
        }),
    );

    container(column![input, followers].spacing(12))
        .padding([16, 24])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.bg_medium)),
            border: Border { width: 0.0, ..Border::default() },
            ..Default::default()
        })
        .into()
}

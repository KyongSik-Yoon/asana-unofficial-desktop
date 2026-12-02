package localapi

import (
	"html"
	"regexp"
	"sort"
	"strings"
)

// ---- IPC types (docs/IPC.md) ----

type Ref struct {
	GID  string `json:"gid"`
	Name string `json:"name"`
}

type TagRef struct {
	GID   string  `json:"gid"`
	Name  string  `json:"name"`
	Color *string `json:"color,omitempty"`
}

type TaskLinkRef struct {
	GID       string `json:"gid"`
	Name      string `json:"name"`
	Completed bool   `json:"completed"`
}

type UserRef struct {
	GID   string  `json:"gid"`
	Name  string  `json:"name"`
	Photo *string `json:"photo"`
}

type ProjectRef struct {
	GID   string  `json:"gid"`
	Name  string  `json:"name"`
	Color *string `json:"color"`
	Icon  *string `json:"icon"`
}

// ProjectSummary 는 워크스페이스 전체 프로젝트 목록(GET /v1/projects)의 한 항목이다.
type ProjectSummary struct {
	GID            string   `json:"gid"`
	Name           string   `json:"name"`
	Color          *string  `json:"color"`
	Icon           *string  `json:"icon"`
	Owner          *UserRef `json:"owner"`
	Team           *Ref     `json:"team"`
	PrivacySetting string   `json:"privacy_setting"`
	ModifiedAt     string   `json:"modified_at"`
	Status         *Status  `json:"status"`
}

type CustomStatus struct {
	GID   string `json:"gid,omitempty"`
	Name  string `json:"name"`
	Color string `json:"color"`
	Abbr  string `json:"abbr"` // 1-char badge Asana shows instead of the checkbox; see statusAbbr
}

type CustomType struct {
	GID  string `json:"gid,omitempty"`
	Name string `json:"name"`
}

type EnumOption struct {
	GID     string  `json:"gid"`
	Name    string  `json:"name"`
	Color   *string `json:"color"`
	Enabled bool    `json:"enabled"`
}

// maxRowFollowers caps TaskRow.Followers (list Collaborators column).
const maxRowFollowers = 8

type TaskRow struct {
	GID             string        `json:"gid"`
	Name            string        `json:"name"`
	Completed       bool          `json:"completed"`
	CompletedAt     *string       `json:"completed_at"`
	DueOn           *string       `json:"due_on"`
	DueAt           *string       `json:"due_at"`
	StartOn         *string       `json:"start_on"`
	ResourceSubtype string        `json:"resource_subtype"`
	Assignee        *UserRef      `json:"assignee"`
	SectionGID      *string       `json:"section_gid"`
	MySectionGID    *string       `json:"my_section_gid"`
	Projects        []ProjectRef  `json:"projects"`
	ParentProjects  []ProjectRef  `json:"parent_projects"`
	Visibility      string        `json:"visibility"`
	NumSubtasks     int           `json:"num_subtasks"`
	NumLikes        int           `json:"num_likes"`
	Liked           bool          `json:"liked"`
	Parent          *Ref          `json:"parent"`
	CustomStatus    *CustomStatus `json:"custom_status"`
	Followers       []UserRef     `json:"followers"`
	Tags            []TagRef      `json:"tags"`
	CustomFields    []CustomField `json:"custom_fields"`
	CreatedAt       string        `json:"created_at"`
	ModifiedAt      string        `json:"modified_at"`
	CreatedBy       *UserRef      `json:"created_by"`
}

type Story struct {
	GID             string   `json:"gid"`
	Type            string   `json:"type"`
	ResourceSubtype string   `json:"resource_subtype"`
	Text            string   `json:"text"`
	HTMLText        string   `json:"html_text"`
	CreatedAt       string   `json:"created_at"`
	CreatedBy       *UserRef `json:"created_by"`
	NumLikes        int      `json:"num_likes"`
	Liked           bool     `json:"liked"`
	IsPinned        bool     `json:"is_pinned"`
	IsEditable      bool     `json:"is_editable"`
	IsEdited        bool     `json:"is_edited"`
	PermalinkURL    string   `json:"permalink_url"`
	// 대댓글 스레드 식별자: 최상위 댓글은 anchor_gid=작업 gid, 대댓글은 anchor_gid=부모 댓글의 comment_gid
	CommentGID      *string  `json:"comment_gid"`
	AnchorGID       *string  `json:"anchor_gid"`
	// 내부 전용: story_reaction_added·comment_liked 등 다른 스토리를 가리키는 참조 gid(story.gid)
	TargetStoryGID  string   `json:"-"`
	// 이모지 반응 묶음(👍 는 num_likes·liked 와 같은 값). Asana 는 반응 쓰기 API 가 없어 👍(liked) 만 바꿀 수 있다.
	ReactionSummary []Reaction `json:"reaction_summary"`
}

type Reaction struct {
	EmojiBase string `json:"emoji_base"`
	Count     int    `json:"count"`
	Reacted   bool   `json:"reacted"`
}

type Membership struct {
	Project ProjectRef `json:"project"`
	Section *Ref       `json:"section"`
}

type CustomField struct {
	GID             string       `json:"gid"`
	Name            string       `json:"name"`
	Description     string       `json:"description,omitempty"`
	Type            string       `json:"type"`
	DisplayValue    *string      `json:"display_value"`
	EnumColor       *string      `json:"enum_color"`
	EnumValueGID    *string      `json:"enum_value_gid,omitempty"`
	MultiEnumValues []EnumOption `json:"multi_enum_values,omitempty"`
	EnumOptions     []EnumOption `json:"enum_options,omitempty"`
	NumberValue     *float64     `json:"number_value,omitempty"`
	TextValue       *string      `json:"text_value,omitempty"`
	DateValue       *string      `json:"date_value,omitempty"`
	Enabled         bool         `json:"enabled"`
}

// Attachment is a file on a task (GET /attachments?parent=). download_url is short-lived; view_url opens it in Asana.
type Attachment struct {
	GID         string `json:"gid"`
	Name        string `json:"name"`
	Host        string `json:"host"`
	ViewURL     string `json:"view_url"`
	DownloadURL string `json:"download_url"`
	CreatedAt   string `json:"created_at"`
	Size        int64  `json:"size"`
}

type TaskDetail struct {
	TaskRow
	Notes     string `json:"notes"`
	HTMLNotes string `json:"html_notes"`
	// ApprovalStatus: approval tasks only (pending | approved | rejected | changes_requested), else ""
	ApprovalStatus      string               `json:"approval_status"`
	Followers           []UserRef            `json:"followers"` // uncapped; shadows TaskRow.Followers
	CustomType          *CustomType          `json:"custom_type"`
	CustomStatusOptions []CustomStatusOption `json:"custom_status_options"`
	PermalinkURL        string               `json:"permalink_url"`
	Memberships         []Membership         `json:"memberships"`
	Tags                []TagRef             `json:"tags"`
	CustomFields        []CustomField        `json:"custom_fields"`
	Dependencies        []TaskLinkRef        `json:"dependencies"`
	Dependents          []TaskLinkRef        `json:"dependents"`
	Attachments         []Attachment         `json:"attachments"`
	InlineImages        map[string]string    `json:"inline_images"`
	Subtasks            []TaskRow            `json:"subtasks"`
	Stories             []Story              `json:"stories"`
}

type WorkObject struct {
	GID             string        `json:"gid"`
	Name            string        `json:"name"`
	ResourceType    string        `json:"resource_type"`
	Completed       bool          `json:"completed"`
	ResourceSubtype string        `json:"resource_subtype"`
	CustomStatus    *CustomStatus `json:"custom_status"`
	NumLikes        int           `json:"num_likes"`
}

type ThreadComment struct {
	GID       string   `json:"gid"`
	CreatedAt string   `json:"created_at"`
	CreatedBy *UserRef `json:"created_by"`
	Text      string   `json:"text"`
	HTMLText  string   `json:"html_text,omitempty"`
}

type Notification struct {
	GID                   string         `json:"gid"`
	CreatedAt             string         `json:"created_at"`
	IsRead                bool           `json:"is_read"`
	CreatedBy             *UserRef       `json:"created_by"`
	StoryResourceSubtype  string         `json:"story_resource_subtype"`
	StoryGID              *string        `json:"story_gid"`
	StoryCommentGID       *string        `json:"story_comment_gid,omitempty"`
	StoryAnchorGID        *string        `json:"story_anchor_gid,omitempty"`
	StoryIsEdited         bool           `json:"story_is_edited,omitempty"`
	StoryTargetGID        *string        `json:"story_target_gid,omitempty"`
	StoryTargetAnchorGID  *string        `json:"story_target_anchor_gid,omitempty"`
	StoryTargetCommentGID *string        `json:"story_target_comment_gid,omitempty"`
	StoryTargetText       string         `json:"story_target_text,omitempty"`
	StoryTargetHTMLText   string         `json:"story_target_html_text,omitempty"`
	ThreadParent          *ThreadComment `json:"thread_parent,omitempty"`
	WorkObjects           []WorkObject   `json:"work_objects"`
	StoryText             string         `json:"story_text"`
	StoryHTMLText         string         `json:"story_html_text"`
	StoryNumLikes         int            `json:"story_num_likes"`
	StoryLiked            bool           `json:"story_liked"`
	StoryReactions        []Reaction     `json:"story_reactions"`
	Project               *ProjectRef    `json:"project"`
	ParentTask            *WorkObject    `json:"parent_task,omitempty"`
}

// InboxPage 는 GET /v1/inbox 페이지네이션 응답이다.
type InboxPage struct {
	Notifications []Notification `json:"notifications"`
	NextOffset    *string        `json:"next_offset"`
}

type Me struct {
	GID        string  `json:"gid"`
	Name       string  `json:"name"`
	Email      string  `json:"email"`
	Photo      *string `json:"photo"`
	Workspaces []Ref   `json:"workspaces"`
	Workspace  Ref     `json:"workspace"`
}

type Sidebar struct {
	Favorites  []ProjectRef `json:"favorites"`
	Projects   []ProjectRef `json:"projects"`
	Teams      []Ref        `json:"teams"`
	Portfolios []ProjectRef `json:"portfolios"`
}

type MyTasks struct {
	ListGID  string    `json:"list_gid"`
	Sections []Ref     `json:"sections"`
	Tasks    []TaskRow `json:"tasks"`
}

type ProjectView struct {
	GID          string    `json:"gid"`
	Name         string    `json:"name"`
	Color        *string   `json:"color"`
	Icon         *string   `json:"icon"`
	Sections     []Ref     `json:"sections"`
	Tasks        []TaskRow `json:"tasks"`
	PermalinkURL string    `json:"permalink_url"`
	// 프로젝트 설정·권한·상태(웹 "Edit project settings"·"Share"·"Set status")
	Notes               string        `json:"notes"`
	DueOn               *string       `json:"due_on"`
	StartOn             *string       `json:"start_on"`
	Owner               *UserRef      `json:"owner"`
	Team                *Ref          `json:"team"`
	PrivacySetting      string        `json:"privacy_setting"`
	Members             []UserRef     `json:"members"`
	Status              *Status       `json:"status"`
	CustomFieldSettings []CustomField `json:"custom_field_settings"`
	DefaultCustomType   *CustomType   `json:"default_custom_type"`
}

// Status is the project's current status update (status_type: on_track|at_risk|off_track|on_hold|complete).
type Status struct {
	Type  string `json:"status_type"`
	Title string `json:"title"`
}

type ProjectBrief struct {
	GID      string `json:"gid"`
	Title    string `json:"title"`
	Text     string `json:"text"`
	HTMLText string `json:"html_text"`
}

type StatusUpdate struct {
	GID       string   `json:"gid"`
	Type      string   `json:"status_type"`
	Title     string   `json:"title"`
	Text      string   `json:"text"`
	HTMLText  string   `json:"html_text"`
	CreatedAt string   `json:"created_at"`
	CreatedBy *UserRef `json:"created_by"`
}

type ProjectOverview struct {
	GID            string         `json:"gid"`
	Name           string         `json:"name"`
	Notes          string         `json:"notes"`
	DueOn          *string        `json:"due_on"`
	StartOn        *string        `json:"start_on"`
	Owner          *UserRef       `json:"owner"`
	Team           *Ref           `json:"team"`
	PrivacySetting string         `json:"privacy_setting"`
	Members        []UserRef      `json:"members"`
	Brief          *ProjectBrief  `json:"brief"`
	StatusUpdates  []StatusUpdate `json:"status_updates"`
}

// PortfolioRef 는 포트폴리오 목록(GET /v1/portfolios)의 한 항목이다.
type PortfolioRef struct {
	GID   string  `json:"gid"`
	Name  string  `json:"name"`
	Color *string `json:"color"`
}

// PortfolioItem 은 포트폴리오 안에 포함된 프로젝트 또는 하위 포트폴리오 항목이다.
type PortfolioItem struct {
	GID          string   `json:"gid"`
	Name         string   `json:"name"`
	ResourceType string   `json:"resource_type"`
	Color        *string  `json:"color"`
	Icon         *string  `json:"icon"`
	Owner        *UserRef `json:"owner"`
	DueOn        *string  `json:"due_on"`
	Status       *Status  `json:"status"`
}

// PortfolioDetail 은 개별 포트폴리오 상세(GET /v1/portfolios/{gid}) 응답이다.
type PortfolioDetail struct {
	GID          string          `json:"gid"`
	Name         string          `json:"name"`
	Color        *string         `json:"color"`
	PermalinkURL string          `json:"permalink_url"`
	Owner        *UserRef        `json:"owner"`
	Status       *Status         `json:"status"`
	Items        []PortfolioItem `json:"items"`
}

// TeamDetail 은 개별 팀 상세(GET /v1/teams/{gid}) 응답이다.
type TeamDetail struct {
	GID             string           `json:"gid"`
	Name            string           `json:"name"`
	Description     string           `json:"description"`
	HTMLDescription string           `json:"html_description"`
	Visibility      string           `json:"visibility"`
	PermalinkURL    string           `json:"permalink_url"`
	Members         []UserRef        `json:"members"`
	Projects        []ProjectSummary `json:"projects"`
}

// UserProfile 은 개별 사용자 프로필(GET /v1/users/{gid}) 응답이다.
type UserProfile struct {
	GID   string    `json:"gid"`
	Name  string    `json:"name"`
	Email string    `json:"email"`
	Photo *string   `json:"photo"`
	Teams []Ref     `json:"teams"`
	Tasks []TaskRow `json:"tasks"`
}

// ProjectCustomize 는 프로젝트 Customize 다이얼로그용 태스크 템플릿·워크스페이스 커스텀 필드 응답이다.
type ProjectCustomize struct {
	TaskTemplates   []Ref         `json:"task_templates"`
	WorkspaceFields []CustomField `json:"workspace_fields"`
}

// ---- raw Asana shapes ----

type aTeam struct {
	GID             string `json:"gid"`
	Name            string `json:"name"`
	Description     string `json:"description"`
	HTMLDescription string `json:"html_description"`
	Visibility      string `json:"visibility"`
	PermalinkURL    string `json:"permalink_url"`
}

type aPortfolio struct {
	GID           string  `json:"gid"`
	Name          string  `json:"name"`
	Color         *string `json:"color"`
	PermalinkURL  string  `json:"permalink_url"`
	Owner         *aUser  `json:"owner"`
	CurrentStatus *struct {
		StatusType string `json:"status_type"`
		Title      string `json:"title"`
	} `json:"current_status_update"`
}

type aPortfolioItem struct {
	GID           string  `json:"gid"`
	Name          string  `json:"name"`
	ResourceType  string  `json:"resource_type"`
	Color         *string `json:"color"`
	Icon          *string `json:"icon"`
	Owner         *aUser  `json:"owner"`
	DueOn         *string `json:"due_on"`
	CurrentStatus *struct {
		StatusType string `json:"status_type"`
		Title      string `json:"title"`
	} `json:"current_status_update"`
}

type aPhoto struct {
	Image60 *string `json:"image_60x60"`
}

type aUser struct {
	GID   string  `json:"gid"`
	Name  string  `json:"name"`
	Email string  `json:"email"`
	Photo *aPhoto `json:"photo"`
}

func (u *aUser) ref() *UserRef {
	if u == nil || u.GID == "" {
		return nil
	}
	r := &UserRef{GID: u.GID, Name: u.Name}
	if u.Photo != nil {
		r.Photo = u.Photo.Image60
	}
	return r
}

type aRef struct {
	GID  string `json:"gid"`
	Name string `json:"name"`
}

type aTag struct {
	GID   string  `json:"gid"`
	Name  string  `json:"name"`
	Color *string `json:"color"`
}

type aTaskLink struct {
	GID       string `json:"gid"`
	Name      string `json:"name"`
	Completed bool   `json:"completed"`
}

type aProject struct {
	GID            string  `json:"gid"`
	Name           string  `json:"name"`
	Color          *string `json:"color"`
	Icon           *string `json:"icon"`
	PermalinkURL   string  `json:"permalink_url"`
	Notes          string  `json:"notes"`
	DueOn          *string `json:"due_on"`
	StartOn        *string `json:"start_on"`
	Owner          *aUser  `json:"owner"`
	Team           *aRef   `json:"team"`
	Public         *bool   `json:"public"`
	PrivacySetting string  `json:"privacy_setting"`
	ModifiedAt     string  `json:"modified_at"`
	Members        []aUser `json:"members"`
	CurrentStatus  *struct {
		StatusType string `json:"status_type"`
		Title      string `json:"title"`
	} `json:"current_status_update"`
	CustomFieldSettings []struct {
		CustomField *aCustomField `json:"custom_field"`
	} `json:"custom_field_settings"`
	ProjectBrief *struct {
		GID      string `json:"gid"`
		Title    string `json:"title"`
		Text     string `json:"text"`
		HTMLText string `json:"html_text"`
	} `json:"project_brief"`
}

func (p aProject) ref() ProjectRef {
	return ProjectRef{GID: p.GID, Name: p.Name, Color: p.Color, Icon: p.Icon}
}

type aMembership struct {
	Project *aProject `json:"project"`
	Section *aRef     `json:"section"`
}

type aEnumOption struct {
	GID     string  `json:"gid"`
	Name    string  `json:"name"`
	Color   *string `json:"color"`
	Enabled *bool   `json:"enabled"`
}

type aCustomField struct {
	GID          string        `json:"gid"`
	Name         string        `json:"name"`
	Description  string        `json:"description"`
	Type         string        `json:"type"`
	DisplayValue *string       `json:"display_value"`
	EnumValue    *aEnumOption  `json:"enum_value"`
	MultiEnum    []aEnumOption `json:"multi_enum_values"`
	EnumOptions  []aEnumOption `json:"enum_options"`
	NumberValue  *float64      `json:"number_value"`
	TextValue    *string       `json:"text_value"`
	DateValue    *struct {
		Date *string `json:"date"`
	} `json:"date_value"`
	Enabled *bool `json:"enabled"`
}

type aParent struct {
	GID             string     `json:"gid"`
	Name            string     `json:"name"`
	Completed       bool       `json:"completed"`
	ResourceSubtype string     `json:"resource_subtype"`
	Projects        []aProject `json:"projects"`
	CustomStatus    *struct {
		GID   string `json:"gid"`
		Name  string `json:"name"`
		Color string `json:"color"`
	} `json:"custom_type_status_option"`
	CustomType *struct {
		GID  string `json:"gid"`
		Name string `json:"name"`
	} `json:"custom_type"`
}

type aTask struct {
	GID             string         `json:"gid"`
	Name            string         `json:"name"`
	Completed       bool           `json:"completed"`
	CompletedAt     *string        `json:"completed_at"`
	DueOn           *string        `json:"due_on"`
	DueAt           *string        `json:"due_at"`
	StartOn         *string        `json:"start_on"`
	ResourceSubtype string         `json:"resource_subtype"`
	Assignee        *aUser         `json:"assignee"`
	AssigneeSection *aRef          `json:"assignee_section"`
	Projects        []aProject     `json:"projects"`
	NumSubtasks     int            `json:"num_subtasks"`
	NumLikes        int            `json:"num_likes"`
	Liked           bool           `json:"liked"`
	Parent          *aParent       `json:"parent"`
	Memberships     []aMembership  `json:"memberships"`
	Notes           string         `json:"notes"`
	HTMLNotes       string         `json:"html_notes"`
	ApprovalStatus  string         `json:"approval_status"`
	CreatedAt       string         `json:"created_at"`
	ModifiedAt      string         `json:"modified_at"`
	CreatedBy       *aUser         `json:"created_by"`
	Followers       []aUser        `json:"followers"`
	PermalinkURL    string         `json:"permalink_url"`
	Tags            []aTag         `json:"tags"`
	CustomFields    []aCustomField `json:"custom_fields"`
	Dependencies    []aTaskLink    `json:"dependencies"`
	Dependents      []aTaskLink    `json:"dependents"`
	CustomStatus    *struct {
		GID   string `json:"gid"`
		Name  string `json:"name"`
		Color string `json:"color"`
	} `json:"custom_type_status_option"`
	CustomType *struct {
		GID  string `json:"gid"`
		Name string `json:"name"`
	} `json:"custom_type"`
}

type aStory struct {
	GID             string     `json:"gid"`
	Type            string     `json:"type"`
	ResourceSubtype string     `json:"resource_subtype"`
	Text            string     `json:"text"`
	HTMLText        string     `json:"html_text"`
	CreatedAt       string     `json:"created_at"`
	CreatedBy       *aUser     `json:"created_by"`
	NumLikes        int        `json:"num_likes"`
	Liked           bool       `json:"liked"`
	IsPinned        bool       `json:"is_pinned"`
	IsEditable      bool       `json:"is_editable"`
	IsEdited        bool       `json:"is_edited"`
	PermalinkURL    string     `json:"permalink_url"`
	CommentGID      *string    `json:"comment_gid"`
	AnchorGID       *string    `json:"anchor_gid"`
	Story           *aRef      `json:"story"`
	ReactionSummary []Reaction `json:"reaction_summary"`
}

type aNotificationStory struct {
	GID             string     `json:"gid"`
	Text            string     `json:"text"`
	HTMLText        string     `json:"html_text"`
	NumLikes        int        `json:"num_likes"`
	Liked           bool       `json:"liked"`
	ReactionSummary []Reaction `json:"reaction_summary"`
}

type aNotification struct {
	GID       string `json:"gid"`
	CreatedAt string `json:"created_at"`
	IsRead    bool   `json:"is_read"`
	CreatedBy *aUser `json:"created_by"`
	Story     *struct {
		GID             string              `json:"gid"`
		CommentGID      *string             `json:"comment_gid"`
		AnchorGID       *string             `json:"anchor_gid"`
		IsEdited        bool                `json:"is_edited"`
		Text            string              `json:"text"`
		HTMLText        string              `json:"html_text"`
		NumLikes        int                 `json:"num_likes"`
		Liked           bool                `json:"liked"`
		ReactionSummary []Reaction          `json:"reaction_summary"`
		Story           *aNotificationStory `json:"story"`
	} `json:"story"`
	StoryResourceSubtype string `json:"story_resource_subtype"`
	WorkObjects          []struct {
		GID          string     `json:"gid"`
		Name         string     `json:"name"`
		ResourceType string     `json:"resource_type"`
		Projects     []aProject `json:"projects"`
	} `json:"work_objects"`
}

// ---- mapping ----

func toEnumOpt(o aEnumOption) EnumOption {
	en := true
	if o.Enabled != nil {
		en = *o.Enabled
	}
	return EnumOption{GID: o.GID, Name: o.Name, Color: o.Color, Enabled: en}
}

func toCustomField(c aCustomField) CustomField {
	en := true
	if c.Enabled != nil {
		en = *c.Enabled
	}
	cf := CustomField{
		GID: c.GID, Name: c.Name, Description: c.Description, Type: c.Type, DisplayValue: c.DisplayValue,
		NumberValue: c.NumberValue, TextValue: c.TextValue, Enabled: en,
	}
	if c.EnumValue != nil {
		cf.EnumColor = c.EnumValue.Color
		if c.EnumValue.GID != "" {
			g := c.EnumValue.GID
			cf.EnumValueGID = &g
		}
	}
	if c.DateValue != nil {
		cf.DateValue = c.DateValue.Date
	}
	for _, m := range c.MultiEnum {
		cf.MultiEnumValues = append(cf.MultiEnumValues, toEnumOpt(m))
	}
	for _, o := range c.EnumOptions {
		cf.EnumOptions = append(cf.EnumOptions, toEnumOpt(o))
	}
	return cf
}

func taskVisibility(a aTask) string {
	if a.Parent != nil && a.Parent.GID != "" {
		return "parent"
	}
	if len(a.Projects) == 0 {
		if len(a.Followers) > 1 {
			return "collaborators"
		}
		return "private"
	}
	for _, p := range a.Projects {
		if p.PrivacySetting == "public_to_workspace" {
			return "workspace"
		}
		if p.PrivacySetting == "" && (p.Public == nil || *p.Public) {
			return "workspace"
		}
	}
	return "collaborators"
}

func toRow(a aTask, sectionGID *string, ab typeOptions) TaskRow {
	r := TaskRow{
		GID: a.GID, Name: a.Name, Completed: a.Completed, CompletedAt: a.CompletedAt,
		DueOn: a.DueOn, DueAt: a.DueAt, StartOn: a.StartOn, ResourceSubtype: a.ResourceSubtype,
		Assignee: a.Assignee.ref(), SectionGID: sectionGID, MySectionGID: myTaskSection(a),
		Projects: []ProjectRef{}, ParentProjects: []ProjectRef{}, Visibility: taskVisibility(a),
		NumSubtasks: a.NumSubtasks, NumLikes: a.NumLikes, Liked: a.Liked,
		Followers: []UserRef{}, Tags: []TagRef{}, CustomFields: []CustomField{},
		CreatedAt: a.CreatedAt, ModifiedAt: a.ModifiedAt, CreatedBy: a.CreatedBy.ref(),
	}
	if a.CustomStatus != nil && a.CustomStatus.Name != "" {
		r.CustomStatus = &CustomStatus{GID: a.CustomStatus.GID, Name: a.CustomStatus.Name, Color: a.CustomStatus.Color, Abbr: ab.abbr(a)}
	}
	for _, f := range a.Followers {
		if len(r.Followers) >= maxRowFollowers {
			break
		}
		if u := f.ref(); u != nil {
			r.Followers = append(r.Followers, *u)
		}
	}
	for _, p := range a.Projects {
		r.Projects = append(r.Projects, p.ref())
	}
	if a.Parent != nil && a.Parent.GID != "" {
		r.Parent = &Ref{GID: a.Parent.GID, Name: a.Parent.Name}
		for _, p := range a.Parent.Projects {
			r.ParentProjects = append(r.ParentProjects, p.ref())
		}
	}
	for _, t := range a.Tags {
		r.Tags = append(r.Tags, TagRef{GID: t.GID, Name: t.Name, Color: t.Color})
	}
	for _, c := range a.CustomFields {
		r.CustomFields = append(r.CustomFields, toCustomField(c))
	}
	return r
}

// sectionIn returns the section gid of a's membership in project gid.
func sectionIn(a aTask, projectGID string) *string {
	for _, m := range a.Memberships {
		if m.Project != nil && m.Project.GID == projectGID && m.Section != nil && m.Section.GID != "" {
			s := m.Section.GID
			return &s
		}
	}
	return nil
}

func myTaskSection(a aTask) *string {
	if a.AssigneeSection != nil && a.AssigneeSection.GID != "" {
		s := a.AssigneeSection.GID
		return &s
	}
	return nil
}

func toStory(a aStory) Story {
	target := ""
	if a.Story != nil {
		target = a.Story.GID
	}
	return Story{GID: a.GID, Type: a.Type, ResourceSubtype: a.ResourceSubtype, Text: a.Text, HTMLText: a.HTMLText,
		CreatedAt: a.CreatedAt, CreatedBy: a.CreatedBy.ref(), NumLikes: a.NumLikes, Liked: a.Liked,
		IsPinned: a.IsPinned, IsEditable: a.IsEditable, IsEdited: a.IsEdited, PermalinkURL: a.PermalinkURL,
		CommentGID: a.CommentGID, AnchorGID: a.AnchorGID, TargetStoryGID: target,
		ReactionSummary: append([]Reaction{}, a.ReactionSummary...)}
}

func toStories(in []aStory) []Story {
	out := make([]Story, 0, len(in))
	for _, s := range in {
		out = append(out, toStory(s))
	}
	// newest last
	sort.SliceStable(out, func(i, j int) bool { return out[i].CreatedAt < out[j].CreatedAt })
	return out
}

func toDetail(a aTask, subs []aTask, stories []aStory, ab typeOptions) *TaskDetail {
	d := &TaskDetail{
		TaskRow: toRow(a, nil, ab), Notes: a.Notes, HTMLNotes: a.HTMLNotes, PermalinkURL: a.PermalinkURL, ApprovalStatus: a.ApprovalStatus,
		Followers: []UserRef{}, CustomStatusOptions: []CustomStatusOption{}, Memberships: []Membership{},
		Tags: []TagRef{}, CustomFields: []CustomField{}, Dependencies: []TaskLinkRef{}, Dependents: []TaskLinkRef{},
		Subtasks: []TaskRow{}, Stories: toStories(stories), Attachments: []Attachment{}, InlineImages: map[string]string{},
	}
	if a.CustomType != nil && a.CustomType.Name != "" {
		d.CustomType = &CustomType{GID: a.CustomType.GID, Name: a.CustomType.Name}
		if opts := ab.options(a.CustomType.GID); len(opts) > 0 {
			d.CustomStatusOptions = opts
		}
	}
	for _, f := range a.Followers {
		if r := f.ref(); r != nil {
			d.Followers = append(d.Followers, *r)
		}
	}
	for _, m := range a.Memberships {
		if m.Project == nil {
			continue
		}
		mm := Membership{Project: m.Project.ref()}
		if m.Section != nil && m.Section.GID != "" {
			mm.Section = &Ref{GID: m.Section.GID, Name: m.Section.Name}
		}
		d.Memberships = append(d.Memberships, mm)
		if d.SectionGID == nil && mm.Section != nil {
			s := mm.Section.GID
			d.SectionGID = &s
		}
	}
	if d.SectionGID == nil {
		d.SectionGID = myTaskSection(a)
	}
	for _, t := range a.Tags {
		d.Tags = append(d.Tags, TagRef{GID: t.GID, Name: t.Name, Color: t.Color})
	}
	for _, c := range a.CustomFields {
		d.CustomFields = append(d.CustomFields, toCustomField(c))
	}
	for _, t := range a.Dependencies {
		d.Dependencies = append(d.Dependencies, TaskLinkRef{GID: t.GID, Name: t.Name, Completed: t.Completed})
	}
	for _, t := range a.Dependents {
		d.Dependents = append(d.Dependents, TaskLinkRef{GID: t.GID, Name: t.Name, Completed: t.Completed})
	}
	for _, s := range subs {
		d.Subtasks = append(d.Subtasks, toRow(s, nil, ab))
	}
	return d
}

func toNotification(a aNotification) Notification {
	n := Notification{
		GID: a.GID, CreatedAt: a.CreatedAt, IsRead: a.IsRead, CreatedBy: a.CreatedBy.ref(),
		StoryResourceSubtype: a.StoryResourceSubtype, WorkObjects: []WorkObject{}, StoryReactions: []Reaction{},
	}
	if a.Story != nil && a.Story.GID != "" {
		g := a.Story.GID
		n.StoryGID = &g
	}
	if a.Story != nil {
		if a.Story.CommentGID != nil && *a.Story.CommentGID != "" {
			cg := *a.Story.CommentGID
			n.StoryCommentGID = &cg
		}
		if a.Story.AnchorGID != nil && *a.Story.AnchorGID != "" {
			ag := *a.Story.AnchorGID
			n.StoryAnchorGID = &ag
		}
		n.StoryIsEdited = a.Story.IsEdited
		n.StoryText = a.Story.Text
		n.StoryHTMLText = a.Story.HTMLText
		n.StoryNumLikes = a.Story.NumLikes
		n.StoryLiked = a.Story.Liked
		if len(a.Story.ReactionSummary) > 0 {
			n.StoryReactions = append([]Reaction{}, a.Story.ReactionSummary...)
		}
		// 멘션은 text 에 프로필 URL 로 들어온다 — html_text 에서 "@이름" 으로 된 평문을 만든다(웹 알약과 같은 글)
		if a.Story.HTMLText != "" {
			n.StoryText = htmlToPlain(a.Story.HTMLText)
		}
		// 실계정 Notification API 는 story.story.gid 를 알림 story 자기 자신과 같게 내려주므로 자기 참조는 무시한다.
		if a.Story.Story != nil && a.Story.Story.GID != "" && a.Story.Story.GID != a.Story.GID {
			tg := a.Story.Story.GID
			n.StoryTargetGID = &tg
			n.StoryTargetText = a.Story.Story.Text
			n.StoryTargetHTMLText = a.Story.Story.HTMLText
			if a.Story.Story.HTMLText != "" {
				n.StoryTargetText = htmlToPlain(a.Story.Story.HTMLText)
			}
			if n.StoryNumLikes == 0 && len(n.StoryReactions) == 0 {
				n.StoryNumLikes = a.Story.Story.NumLikes
				n.StoryLiked = a.Story.Story.Liked
				if len(a.Story.Story.ReactionSummary) > 0 {
					n.StoryReactions = append([]Reaction{}, a.Story.Story.ReactionSummary...)
				}
			}
		}
	}
	for _, w := range a.WorkObjects {
		n.WorkObjects = append(n.WorkObjects, WorkObject{GID: w.GID, Name: w.Name, ResourceType: w.ResourceType})
		if n.Project == nil && w.ResourceType == "task" && len(w.Projects) > 0 {
			p := w.Projects[0].ref()
			n.Project = &p
		}
	}
	return n
}

func refs(in []aRef) []Ref {
	out := make([]Ref, 0, len(in))
	for _, r := range in {
		out = append(out, Ref{GID: r.GID, Name: r.Name})
	}
	return out
}

func projectRefs(in []aProject) []ProjectRef {
	out := make([]ProjectRef, 0, len(in))
	for _, p := range in {
		out = append(out, p.ref())
	}
	return out
}

// toProjectSummary 는 원시 Asana 프로젝트를 전체 목록 응답 형식으로 변환한다.
func toProjectSummary(p aProject) ProjectSummary {
	out := ProjectSummary{
		GID:            p.GID,
		Name:           p.Name,
		Color:          p.Color,
		Icon:           p.Icon,
		Owner:          p.Owner.ref(),
		PrivacySetting: p.PrivacySetting,
		ModifiedAt:     p.ModifiedAt,
	}
	if p.Team != nil && p.Team.GID != "" {
		out.Team = &Ref{GID: p.Team.GID, Name: p.Team.Name}
	}
	if p.CurrentStatus != nil && p.CurrentStatus.StatusType != "" {
		out.Status = &Status{Type: p.CurrentStatus.StatusType, Title: p.CurrentStatus.Title}
	}
	return out
}

// toPortfolioRef 는 원시 Asana 포트폴리오를 목록 항목 형식으로 변환한다.
func toPortfolioRef(p aPortfolio) PortfolioRef {
	return PortfolioRef{GID: p.GID, Name: p.Name, Color: p.Color}
}

// toPortfolioItem 은 포트폴리오 항목 원시 데이터를 IPC 형식으로 변환한다.
func toPortfolioItem(it aPortfolioItem) PortfolioItem {
	out := PortfolioItem{
		GID:          it.GID,
		Name:         it.Name,
		ResourceType: it.ResourceType,
		Color:        it.Color,
		Icon:         it.Icon,
		Owner:        it.Owner.ref(),
		DueOn:        it.DueOn,
	}
	if it.CurrentStatus != nil && it.CurrentStatus.StatusType != "" {
		out.Status = &Status{Type: it.CurrentStatus.StatusType, Title: it.CurrentStatus.Title}
	}
	return out
}

// toPortfolioDetail 은 원시 포트폴리오와 항목 목록을 상세 응답 형식으로 합친다.
func toPortfolioDetail(p aPortfolio, items []aPortfolioItem) *PortfolioDetail {
	out := &PortfolioDetail{
		GID:          p.GID,
		Name:         p.Name,
		Color:        p.Color,
		PermalinkURL: p.PermalinkURL,
		Owner:        p.Owner.ref(),
		Items:        make([]PortfolioItem, 0, len(items)),
	}
	if p.CurrentStatus != nil && p.CurrentStatus.StatusType != "" {
		out.Status = &Status{Type: p.CurrentStatus.StatusType, Title: p.CurrentStatus.Title}
	}
	for _, it := range items {
		out.Items = append(out.Items, toPortfolioItem(it))
	}
	return out
}

// toTeamDetail 은 원시 팀 메타·멤버·프로젝트 목록을 팀 상세 응답 형식으로 합친다.
func toTeamDetail(t aTeam, users []aUser, projects []aProject) *TeamDetail {
	out := &TeamDetail{
		GID:             t.GID,
		Name:            t.Name,
		Description:     t.Description,
		HTMLDescription: t.HTMLDescription,
		Visibility:      t.Visibility,
		PermalinkURL:    t.PermalinkURL,
		Members:         make([]UserRef, 0, len(users)),
		Projects:        make([]ProjectSummary, 0, len(projects)),
	}
	for _, u := range users {
		if r := u.ref(); r != nil {
			out.Members = append(out.Members, *r)
		}
	}
	for _, p := range projects {
		out.Projects = append(out.Projects, toProjectSummary(p))
	}
	return out
}

var (
	reBreak = regexp.MustCompile(`(?i)<br\s*/?>|</(p|li|h1|h2|h3|blockquote|pre)>`)
	reTag   = regexp.MustCompile(`<[^>]*>`)
)

// htmlToPlain turns Asana rich text into plain text: line breaks for blocks, tags dropped (mention links keep
// their inner "@Name"), entities unescaped.
func htmlToPlain(h string) string {
	h = reBreak.ReplaceAllString(h, "\n")
	h = reTag.ReplaceAllString(h, "")
	return strings.TrimSpace(html.UnescapeString(h))
}

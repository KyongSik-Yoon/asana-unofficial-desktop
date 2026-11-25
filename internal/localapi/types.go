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

type CustomStatus struct {
	Name  string `json:"name"`
	Color string `json:"color"`
	Abbr  string `json:"abbr"` // 1-char badge Asana shows instead of the checkbox; see statusAbbr
}

type CustomType struct {
	Name string `json:"name"`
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
	Projects        []ProjectRef  `json:"projects"`
	NumSubtasks     int           `json:"num_subtasks"`
	NumLikes        int           `json:"num_likes"`
	Liked           bool          `json:"liked"`
	Parent          *Ref          `json:"parent"`
	CustomStatus    *CustomStatus `json:"custom_status"`
	Followers       []UserRef     `json:"followers"`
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
	GID          string  `json:"gid"`
	Name         string  `json:"name"`
	Type         string  `json:"type"`
	DisplayValue *string `json:"display_value"`
	EnumColor    *string `json:"enum_color"`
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
	ApprovalStatus string        `json:"approval_status"`
	Followers      []UserRef     `json:"followers"` // uncapped; shadows TaskRow.Followers
	CustomType     *CustomType   `json:"custom_type"`
	PermalinkURL   string        `json:"permalink_url"`
	Memberships    []Membership  `json:"memberships"`
	Tags           []Ref         `json:"tags"`
	CustomFields   []CustomField `json:"custom_fields"`
	Dependencies   []Ref         `json:"dependencies"`
	Attachments    []Attachment  `json:"attachments"`
	Subtasks       []TaskRow     `json:"subtasks"`
	Stories        []Story       `json:"stories"`
}

type WorkObject struct {
	GID          string `json:"gid"`
	Name         string `json:"name"`
	ResourceType string `json:"resource_type"`
}

type Notification struct {
	GID                  string       `json:"gid"`
	CreatedAt            string       `json:"created_at"`
	IsRead               bool         `json:"is_read"`
	CreatedBy            *UserRef     `json:"created_by"`
	StoryResourceSubtype string       `json:"story_resource_subtype"`
	StoryGID             *string      `json:"story_gid"`
	WorkObjects          []WorkObject `json:"work_objects"`
	StoryText            string       `json:"story_text"`
	Project              *ProjectRef  `json:"project"`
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
	Favorites []ProjectRef `json:"favorites"`
	Projects  []ProjectRef `json:"projects"`
	Teams     []Ref        `json:"teams"`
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
	Notes          string    `json:"notes"`
	DueOn          *string   `json:"due_on"`
	StartOn        *string   `json:"start_on"`
	Owner          *UserRef  `json:"owner"`
	Team           *Ref      `json:"team"`
	PrivacySetting string    `json:"privacy_setting"`
	Members        []UserRef `json:"members"`
	Status         *Status   `json:"status"`
}

// Status is the project's current status update (status_type: on_track|at_risk|off_track|on_hold|complete).
type Status struct {
	Type  string `json:"status_type"`
	Title string `json:"title"`
}

// ---- raw Asana shapes ----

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
	PrivacySetting string  `json:"privacy_setting"`
	Members        []aUser `json:"members"`
	CurrentStatus  *struct {
		StatusType string `json:"status_type"`
		Title      string `json:"title"`
	} `json:"current_status_update"`
}

func (p aProject) ref() ProjectRef {
	return ProjectRef{GID: p.GID, Name: p.Name, Color: p.Color, Icon: p.Icon}
}

type aMembership struct {
	Project *aProject `json:"project"`
	Section *aRef     `json:"section"`
}

type aCustomField struct {
	GID          string  `json:"gid"`
	Name         string  `json:"name"`
	Type         string  `json:"type"`
	DisplayValue *string `json:"display_value"`
	EnumValue    *struct {
		Color *string `json:"color"`
	} `json:"enum_value"`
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
	Parent          *aRef          `json:"parent"`
	Memberships     []aMembership  `json:"memberships"`
	Notes           string         `json:"notes"`
	HTMLNotes       string         `json:"html_notes"`
	ApprovalStatus  string         `json:"approval_status"`
	CreatedAt       string         `json:"created_at"`
	ModifiedAt      string         `json:"modified_at"`
	CreatedBy       *aUser         `json:"created_by"`
	Followers       []aUser        `json:"followers"`
	PermalinkURL    string         `json:"permalink_url"`
	Tags            []aRef         `json:"tags"`
	CustomFields    []aCustomField `json:"custom_fields"`
	Dependencies    []aRef         `json:"dependencies"`
	CustomStatus    *struct {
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
	ReactionSummary []Reaction `json:"reaction_summary"`
}

type aNotification struct {
	GID       string `json:"gid"`
	CreatedAt string `json:"created_at"`
	IsRead    bool   `json:"is_read"`
	CreatedBy *aUser `json:"created_by"`
	Story     *struct {
		GID      string `json:"gid"`
		Text     string `json:"text"`
		HTMLText string `json:"html_text"`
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

func toRow(a aTask, sectionGID *string, ab typeOptions) TaskRow {
	r := TaskRow{
		GID: a.GID, Name: a.Name, Completed: a.Completed, CompletedAt: a.CompletedAt,
		DueOn: a.DueOn, DueAt: a.DueAt, StartOn: a.StartOn, ResourceSubtype: a.ResourceSubtype,
		Assignee: a.Assignee.ref(), SectionGID: sectionGID, Projects: []ProjectRef{},
		NumSubtasks: a.NumSubtasks, NumLikes: a.NumLikes, Liked: a.Liked, Followers: []UserRef{},
		CreatedAt: a.CreatedAt, ModifiedAt: a.ModifiedAt, CreatedBy: a.CreatedBy.ref(),
	}
	if a.CustomStatus != nil && a.CustomStatus.Name != "" {
		r.CustomStatus = &CustomStatus{Name: a.CustomStatus.Name, Color: a.CustomStatus.Color, Abbr: ab.abbr(a)}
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
	return Story{GID: a.GID, Type: a.Type, ResourceSubtype: a.ResourceSubtype, Text: a.Text, HTMLText: a.HTMLText,
		CreatedAt: a.CreatedAt, CreatedBy: a.CreatedBy.ref(), NumLikes: a.NumLikes, Liked: a.Liked,
		IsPinned: a.IsPinned, IsEditable: a.IsEditable, IsEdited: a.IsEdited, PermalinkURL: a.PermalinkURL,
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
		Followers: []UserRef{}, Memberships: []Membership{}, Tags: []Ref{}, CustomFields: []CustomField{},
		Dependencies: []Ref{}, Subtasks: []TaskRow{}, Stories: toStories(stories), Attachments: []Attachment{},
	}
	if a.CustomType != nil && a.CustomType.Name != "" {
		d.CustomType = &CustomType{Name: a.CustomType.Name}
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
		d.Tags = append(d.Tags, Ref{GID: t.GID, Name: t.Name})
	}
	for _, c := range a.CustomFields {
		cf := CustomField{GID: c.GID, Name: c.Name, Type: c.Type, DisplayValue: c.DisplayValue}
		if c.EnumValue != nil {
			cf.EnumColor = c.EnumValue.Color
		}
		d.CustomFields = append(d.CustomFields, cf)
	}
	for _, t := range a.Dependencies {
		d.Dependencies = append(d.Dependencies, Ref{GID: t.GID, Name: t.Name})
	}
	for _, s := range subs {
		d.Subtasks = append(d.Subtasks, toRow(s, nil, ab))
	}
	return d
}

func toNotification(a aNotification) Notification {
	n := Notification{GID: a.GID, CreatedAt: a.CreatedAt, IsRead: a.IsRead, CreatedBy: a.CreatedBy.ref(),
		StoryResourceSubtype: a.StoryResourceSubtype, WorkObjects: []WorkObject{}}
	if a.Story != nil && a.Story.GID != "" {
		g := a.Story.GID
		n.StoryGID = &g
	}
	if a.Story != nil {
		n.StoryText = a.Story.Text
		// 멘션은 text 에 프로필 URL 로 들어온다 — html_text 에서 "@이름" 으로 된 평문을 만든다(웹 알약과 같은 글)
		if a.Story.HTMLText != "" {
			n.StoryText = htmlToPlain(a.Story.HTMLText)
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

package application

import (
	"fmt"
	"html"
	"html/template"
	"strings"
	"time"
)

// emailCopy is the wording of notification emails in one language. Sentences
// mirror the Portal's (clients/app/src/locales/*/notifications.json) so the
// same event reads the same in the bell and in the inbox. %[1]s is the actor,
// %[2]s the subject and %[3]s a detail: the status, the new assignee, the new
// due date or the keyword.
type emailCopy struct {
	sentences     map[string]string
	status        map[string]string
	apps          map[string]string
	events        map[string]string
	someone       string
	open          string
	openAll       string
	manyHeading   string // %d
	manySubject   string // %d, %s business
	digestHeading string
	digestSubject string // %s business
	why           string
	settings      string
	stop          string // %s event label
	months        [12]string
}

var emailCopies = map[string]emailCopy{
	"en": {
		sentences: map[string]string{
			"assigned":        "%[1]s assigned you %[2]s",
			"assignedNoActor": "You were given %[2]s",
			"mentioned":       "%[1]s mentioned you in %[2]s",
			"commented":       "%[1]s commented on %[2]s",
			"status_changed":  "%[1]s moved %[2]s to %[3]s",
			"due_soon":        "%[2]s is due soon",
			"unblocked":       "%[2]s is no longer blocked",
			"keyword":         "%[1]s wrote “%[3]s” in %[2]s",
			"reassigned":      "%[1]s gave %[2]s to %[3]s",
			"due_changed":     "%[1]s moved the due date of %[2]s to %[3]s",
			"due_cleared":     "%[1]s removed the due date of %[2]s",
		},
		status: map[string]string{"backlog": "Backlog", "todo": "To do", "in_progress": "In progress", "in_review": "In review", "done": "Done", "cancelled": "Cancelled"},
		apps:   map[string]string{"flow": "Work", "hr": "HR", "crm": "CRM", "finance": "Finance", "erp": "Operations", "pos": "POS", "hub": "RTYLR"},
		events: map[string]string{
			"flow.task.assigned": "a task is assigned to me", "flow.task.mentioned": "someone mentions me",
			"flow.task.commented": "someone comments on a task I follow", "flow.task.status_changed": "a task I follow changes status",
			"flow.task.due_soon": "a task is due soon", "flow.task.unblocked": "a task I wait on is unblocked",
			"flow.task.keyword": "one of my keywords is used", "flow.task.reassigned": "a task I follow is reassigned",
			"flow.task.due_changed": "a task I follow gets a new due date",
		},
		someone:       "Someone",
		open:          "Open",
		openAll:       "Open notifications",
		manyHeading:   "You have %d new notifications",
		manySubject:   "%d new notifications in %s",
		digestHeading: "Your daily summary",
		digestSubject: "Your daily summary for %s",
		why:           "You get these emails because of your notification settings.",
		settings:      "Change settings",
		stop:          "Stop emails when %s",
		months:        [12]string{"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"},
	},
	"ar": {
		sentences: map[string]string{
			"assigned":        "مهمة مسندة إليك من %[1]s: %[2]s",
			"assignedNoActor": "مهمة مسندة إليك: %[2]s",
			"mentioned":       "إشارة إليك من %[1]s في %[2]s",
			"commented":       "تعليق جديد من %[1]s على %[2]s",
			"status_changed":  "نُقلت %[2]s إلى %[3]s بواسطة %[1]s",
			"due_soon":        "موعد %[2]s قريب",
			"unblocked":       "لم تعد %[2]s معلّقة",
			"keyword":         "«%[3]s» في %[2]s، من %[1]s",
			"reassigned":      "إسناد %[2]s إلى %[3]s من %[1]s",
			"due_changed":     "تغيير موعد %[2]s إلى %[3]s من %[1]s",
			"due_cleared":     "إزالة موعد %[2]s من %[1]s",
		},
		status: map[string]string{"backlog": "قائمة الانتظار", "todo": "للتنفيذ", "in_progress": "قيد التنفيذ", "in_review": "قيد المراجعة", "done": "تم", "cancelled": "ملغاة"},
		apps:   map[string]string{"flow": "العمل", "hr": "الموارد البشرية", "crm": "إدارة العملاء", "finance": "المالية", "erp": "العمليات", "pos": "نقاط البيع", "hub": "RTYLR"},
		events: map[string]string{
			"flow.task.assigned": "تُسند إليّ مهمة", "flow.task.mentioned": "يشير إليّ أحد",
			"flow.task.commented": "يعلّق أحد على مهمة أتابعها", "flow.task.status_changed": "تتغيّر حالة مهمة أتابعها",
			"flow.task.due_soon": "يقترب موعد مهمة", "flow.task.unblocked": "لا تعود مهمة أنتظرها معلّقة",
			"flow.task.keyword": "تُستخدم إحدى كلماتي", "flow.task.reassigned": "تُسند مهمة أتابعها إلى شخص آخر",
			"flow.task.due_changed": "يتغيّر موعد مهمة أتابعها",
		},
		someone:       "شخص ما",
		open:          "فتح",
		openAll:       "فتح الإشعارات",
		manyHeading:   "إشعارات جديدة لديك (%d)",
		manySubject:   "إشعارات جديدة (%[1]d) في %[2]s",
		digestHeading: "ملخّصك اليومي",
		digestSubject: "ملخّصك اليومي في %s",
		why:           "تصلك هذه الرسائل حسب إعدادات الإشعارات لديك.",
		settings:      "تغيير الإعدادات",
		stop:          "إيقاف الرسائل عندما %s",
		months:        [12]string{"يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"},
	},
	"fr": {
		sentences: map[string]string{
			"assigned":        "%[1]s vous a confié %[2]s",
			"assignedNoActor": "Une tâche vous a été confiée : %[2]s",
			"mentioned":       "Mention de %[1]s dans %[2]s",
			"commented":       "Nouveau commentaire de %[1]s sur %[2]s",
			"status_changed":  "%[1]s a déplacé %[2]s vers %[3]s",
			"due_soon":        "%[2]s arrive bientôt à échéance",
			"unblocked":       "%[2]s n’est plus bloquée",
			"keyword":         "%[1]s a écrit « %[3]s » dans %[2]s",
			"reassigned":      "%[1]s a confié %[2]s à %[3]s",
			"due_changed":     "%[1]s a déplacé l’échéance de %[2]s au %[3]s",
			"due_cleared":     "%[1]s a retiré l’échéance de %[2]s",
		},
		status: map[string]string{"backlog": "Backlog", "todo": "À faire", "in_progress": "En cours", "in_review": "En revue", "done": "Terminé", "cancelled": "Annulé"},
		apps:   map[string]string{"flow": "Work", "hr": "RH", "crm": "CRM", "finance": "Finance", "erp": "Opérations", "pos": "Caisse", "hub": "RTYLR"},
		events: map[string]string{
			"flow.task.assigned": "une tâche m’est confiée", "flow.task.mentioned": "quelqu’un me mentionne",
			"flow.task.commented": "quelqu’un commente une tâche que je suis", "flow.task.status_changed": "le statut d’une tâche que je suis change",
			"flow.task.due_soon": "une tâche arrive à échéance", "flow.task.unblocked": "une tâche que j’attends est débloquée",
			"flow.task.keyword": "un de mes mots-clés est utilisé", "flow.task.reassigned": "une tâche que je suis est réassignée",
			"flow.task.due_changed": "l’échéance d’une tâche que je suis change",
		},
		someone:       "Quelqu’un",
		open:          "Ouvrir",
		openAll:       "Ouvrir les notifications",
		manyHeading:   "Vous avez %d nouvelles notifications",
		manySubject:   "%d nouvelles notifications dans %s",
		digestHeading: "Votre résumé du jour",
		digestSubject: "Votre résumé du jour pour %s",
		why:           "Vous recevez ces e-mails selon vos paramètres de notification.",
		settings:      "Modifier les paramètres",
		stop:          "Ne plus recevoir d’e-mail quand %s",
		months:        [12]string{"janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."},
	},
}

func copyFor(language string) emailCopy {
	if c, ok := emailCopies[language]; ok {
		return c
	}
	return emailCopies["en"]
}

// sentenceKind maps an event type to its sentence, the same way the Portal's
// kindOf does; anything else falls back to the stored title.
func sentenceKind(eventType string, actorID int64) string {
	kind := eventType[strings.LastIndex(eventType, ".")+1:]
	switch kind {
	case "assigned":
		if actorID == 0 {
			return "assignedNoActor"
		}
		return kind
	case "mentioned", "commented", "status_changed", "due_soon", "unblocked", "keyword", "reassigned", "due_changed":
		return kind
	}
	return ""
}

// date reads an ISO day, 2026-12-04, as "Dec 4" in English and "4 ديسمبر" or
// "4 déc." otherwise; anything else is shown as it is.
func (c emailCopy) date(value string) string {
	day, err := time.Parse("2006-01-02", value)
	if err != nil {
		return value
	}
	month := c.months[day.Month()-1]
	if c.months[0] == "Jan" {
		return fmt.Sprintf("%s %d", month, day.Day())
	}
	return fmt.Sprintf("%d %s", day.Day(), month)
}

// sentence returns the notification as markup, with each value escaped and
// isolated so a Latin task name reads correctly inside an Arabic sentence,
// and the same sentence as plain text for a subject line.
func (c emailCopy) sentence(eventType, title, body string, actorID int64, actor, subject string) (template.HTML, string) {
	kind := sentenceKind(eventType, actorID)
	if kind == "due_changed" && body == "" {
		kind = "due_cleared"
	}
	format, ok := c.sentences[kind]
	if !ok || subject == "" {
		return template.HTML("<strong>" + html.EscapeString(title) + "</strong>"), title // #nosec G203 -- escaped above.
	}
	if actor == "" {
		actor = c.someone
	}
	// The third value: a status, the new assignee, a date, or the keyword.
	status := ""
	switch kind {
	case "status_changed":
		status = c.status[body]
		if status == "" {
			status = body
		}
	case "reassigned":
		status = body
	case "due_changed":
		status = c.date(body)
	case "keyword":
		status = title
	}
	strong := func(v string) string {
		return `<strong dir="auto" style="unicode-bidi:isolate;">` + html.EscapeString(v) + "</strong>"
	}
	markup := fmt.Sprintf(format, strong(actor), strong(subject), strong(status))
	plain := fmt.Sprintf(format, actor, subject, status)
	return template.HTML(markup), plain // #nosec G203 -- every value is escaped by strong.
}

// quote is the text shown under a comment or mention, cut to a readable length.
func quote(eventType, body string) string {
	kind := sentenceKind(eventType, 1)
	if kind != "mentioned" && kind != "commented" && kind != "keyword" {
		return ""
	}
	runes := []rune(strings.TrimSpace(body))
	if len(runes) > 240 {
		return string(runes[:239]) + "…"
	}
	return string(runes)
}

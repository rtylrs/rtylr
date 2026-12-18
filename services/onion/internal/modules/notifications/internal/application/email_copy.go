package application

import (
	"fmt"
	"html"
	"html/template"
	"math"
	"strconv"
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
			"assigned":         "%[1]s assigned you %[2]s",
			"assignedNoActor":  "You were given %[2]s",
			"mentioned":        "%[1]s mentioned you in %[2]s",
			"commented":        "%[1]s commented on %[2]s",
			"status_changed":   "%[1]s moved %[2]s to %[3]s",
			"due_soon":         "%[2]s is due soon",
			"unblocked":        "%[2]s is no longer blocked",
			"keyword":          "%[1]s wrote “%[3]s” in %[2]s",
			"reassigned":       "%[1]s gave %[2]s to %[3]s",
			"due_changed":      "%[1]s moved the due date of %[2]s to %[3]s",
			"due_cleared":      "%[1]s removed the due date of %[2]s",
			"lead_assigned":    "%[1]s assigned you the lead %[2]s",
			"deal_assigned":    "%[1]s assigned you the deal %[2]s",
			"stage_changed":    "%[1]s moved %[2]s to %[3]s",
			"requested":        "%[1]s asked for %[2]s, %[3]s",
			"approved":         "%[1]s approved your %[2]s, %[3]s",
			"rejected":         "%[1]s declined your %[2]s, %[3]s",
			"overdue":          "%[2]s is overdue, %[3]s still due",
			"payment_received": "%[1]s recorded a payment of %[3]s on %[2]s",
			"imported":         "%[1]s imported leads for you from %[2]s: %[3]s",
			"captured":         "New lead from %[3]s: %[2]s",
			"received":         "New application for %[2]s: %[3]s",
		},
		status: map[string]string{"backlog": "Backlog", "todo": "To do", "in_progress": "In progress", "in_review": "In review", "done": "Done", "cancelled": "Cancelled"},
		apps:   map[string]string{"flow": "Work", "hr": "HR", "crm": "CRM", "finance": "Finance", "erp": "Operations", "pos": "POS", "recruit": "Recruit", "hub": "RTYLR"},
		events: map[string]string{
			"flow.task.assigned": "a task is assigned to me", "flow.task.mentioned": "someone mentions me",
			"flow.task.commented": "someone comments on a task I follow", "flow.task.status_changed": "a task I follow changes status",
			"flow.task.due_soon": "a task is due soon", "flow.task.unblocked": "a task I wait on is unblocked",
			"flow.task.keyword": "one of my keywords is used", "flow.task.reassigned": "a task I follow is reassigned",
			"flow.task.due_changed": "a task I follow gets a new due date",
			"hr.leave.requested":    "a leave request waits for my approval", "hr.leave.approved": "my leave is approved",
			"hr.leave.rejected": "my leave is declined", "finance.invoice.overdue": "an invoice is overdue",
			"finance.invoice.payment_received": "a payment is recorded on an invoice", "crm.lead.assigned": "a lead is assigned to me",
			"crm.lead.imported": "leads are imported for me", "crm.lead.captured": "a new lead arrives from the website",
			"crm.deal.assigned": "a deal is assigned to me", "crm.deal.stage_changed": "someone moves one of my deals",
			"recruit.application.received": "a new application arrives",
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
			"assigned":         "مهمة مسندة إليك من %[1]s: %[2]s",
			"assignedNoActor":  "مهمة مسندة إليك: %[2]s",
			"mentioned":        "إشارة إليك من %[1]s في %[2]s",
			"commented":        "تعليق جديد من %[1]s على %[2]s",
			"status_changed":   "نُقلت %[2]s إلى %[3]s بواسطة %[1]s",
			"due_soon":         "موعد %[2]s قريب",
			"unblocked":        "لم تعد %[2]s معلّقة",
			"keyword":          "«%[3]s» في %[2]s، من %[1]s",
			"reassigned":       "إسناد %[2]s إلى %[3]s من %[1]s",
			"due_changed":      "تغيير موعد %[2]s إلى %[3]s من %[1]s",
			"due_cleared":      "إزالة موعد %[2]s من %[1]s",
			"lead_assigned":    "عميل محتمل مسند إليك من %[1]s: %[2]s",
			"deal_assigned":    "صفقة مسندة إليك من %[1]s: %[2]s",
			"stage_changed":    "نقل %[2]s إلى %[3]s من %[1]s",
			"requested":        "طلب إجازة من %[1]s: %[2]s، %[3]s",
			"approved":         "الموافقة على %[2]s (%[3]s) من %[1]s",
			"rejected":         "رفض %[2]s (%[3]s) من %[1]s",
			"overdue":          "تأخّر سداد %[2]s، والمبلغ المستحق %[3]s",
			"payment_received": "تسجيل دفعة بقيمة %[3]s على %[2]s من %[1]s",
			"imported":         "عملاء محتملون مستوردون لك من %[2]s بواسطة %[1]s: %[3]s",
			"captured":         "عميل محتمل جديد من %[3]s: %[2]s",
			"received":         "طلب توظيف جديد لوظيفة %[2]s: %[3]s",
		},
		status: map[string]string{"backlog": "قائمة الانتظار", "todo": "للتنفيذ", "in_progress": "قيد التنفيذ", "in_review": "قيد المراجعة", "done": "تم", "cancelled": "ملغاة"},
		apps:   map[string]string{"flow": "العمل", "hr": "الموارد البشرية", "crm": "إدارة العملاء", "finance": "المالية", "erp": "العمليات", "pos": "نقاط البيع", "recruit": "التوظيف", "hub": "RTYLR"},
		events: map[string]string{
			"flow.task.assigned": "تُسند إليّ مهمة", "flow.task.mentioned": "يشير إليّ أحد",
			"flow.task.commented": "يعلّق أحد على مهمة أتابعها", "flow.task.status_changed": "تتغيّر حالة مهمة أتابعها",
			"flow.task.due_soon": "يقترب موعد مهمة", "flow.task.unblocked": "لا تعود مهمة أنتظرها معلّقة",
			"flow.task.keyword": "تُستخدم إحدى كلماتي", "flow.task.reassigned": "تُسند مهمة أتابعها إلى شخص آخر",
			"flow.task.due_changed": "يتغيّر موعد مهمة أتابعها",
			"hr.leave.requested":    "ينتظر طلب إجازة موافقتي", "hr.leave.approved": "تتم الموافقة على إجازتي",
			"hr.leave.rejected": "تُرفض إجازتي", "finance.invoice.overdue": "يتأخّر سداد فاتورة",
			"finance.invoice.payment_received": "تُسجَّل دفعة على فاتورة", "crm.lead.assigned": "يُسند إليّ عميل محتمل",
			"crm.lead.imported": "يُستورد لي عملاء محتملون", "crm.lead.captured": "يصل عميل محتمل جديد من الموقع",
			"crm.deal.assigned": "تُسند إليّ صفقة", "crm.deal.stage_changed": "تُنقل إحدى صفقاتي",
			"recruit.application.received": "يصل طلب توظيف جديد",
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
			"assigned":         "%[1]s vous a confié %[2]s",
			"assignedNoActor":  "Une tâche vous a été confiée : %[2]s",
			"mentioned":        "Mention de %[1]s dans %[2]s",
			"commented":        "Nouveau commentaire de %[1]s sur %[2]s",
			"status_changed":   "%[1]s a déplacé %[2]s vers %[3]s",
			"due_soon":         "%[2]s arrive bientôt à échéance",
			"unblocked":        "%[2]s n’est plus bloquée",
			"keyword":          "%[1]s a écrit « %[3]s » dans %[2]s",
			"reassigned":       "%[1]s a confié %[2]s à %[3]s",
			"due_changed":      "%[1]s a déplacé l’échéance de %[2]s au %[3]s",
			"due_cleared":      "%[1]s a retiré l’échéance de %[2]s",
			"lead_assigned":    "%[1]s vous a confié le prospect %[2]s",
			"deal_assigned":    "%[1]s vous a confié l’affaire %[2]s",
			"stage_changed":    "%[1]s a déplacé %[2]s vers %[3]s",
			"requested":        "%[1]s demande %[2]s, %[3]s",
			"approved":         "%[1]s a approuvé votre demande : %[2]s, %[3]s",
			"rejected":         "%[1]s a refusé votre demande : %[2]s, %[3]s",
			"overdue":          "%[2]s est en retard, reste dû : %[3]s",
			"payment_received": "%[1]s a enregistré un paiement de %[3]s sur %[2]s",
			"imported":         "%[1]s a importé des prospects pour vous depuis %[2]s : %[3]s",
			"captured":         "Nouveau prospect venu de %[3]s : %[2]s",
			"received":         "Nouvelle candidature pour %[2]s\u00a0: %[3]s",
		},
		status: map[string]string{"backlog": "Backlog", "todo": "À faire", "in_progress": "En cours", "in_review": "En revue", "done": "Terminé", "cancelled": "Annulé"},
		apps:   map[string]string{"flow": "Work", "hr": "RH", "crm": "CRM", "finance": "Finance", "erp": "Opérations", "pos": "Caisse", "recruit": "Recrutement", "hub": "RTYLR"},
		events: map[string]string{
			"flow.task.assigned": "une tâche m’est confiée", "flow.task.mentioned": "quelqu’un me mentionne",
			"flow.task.commented": "quelqu’un commente une tâche que je suis", "flow.task.status_changed": "le statut d’une tâche que je suis change",
			"flow.task.due_soon": "une tâche arrive à échéance", "flow.task.unblocked": "une tâche que j’attends est débloquée",
			"flow.task.keyword": "un de mes mots-clés est utilisé", "flow.task.reassigned": "une tâche que je suis est réassignée",
			"flow.task.due_changed": "l’échéance d’une tâche que je suis change",
			"hr.leave.requested":    "une demande de congé attend mon accord", "hr.leave.approved": "mon congé est approuvé",
			"hr.leave.rejected": "mon congé est refusé", "finance.invoice.overdue": "une facture est en retard",
			"finance.invoice.payment_received": "un paiement est enregistré sur une facture", "crm.lead.assigned": "un prospect m’est confié",
			"crm.lead.imported": "des prospects sont importés pour moi", "crm.lead.captured": "un nouveau prospect arrive du site web",
			"crm.deal.assigned": "une affaire m’est confiée", "crm.deal.stage_changed": "quelqu’un déplace une de mes affaires",
			"recruit.application.received": "une nouvelle candidature arrive",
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
		// Leads and deals say what was assigned; a task is the plain case.
		if object := objectOf(eventType); object == "lead" || object == "deal" {
			return object + "_assigned"
		}
		if actorID == 0 {
			return "assignedNoActor"
		}
		return kind
	case "mentioned", "commented", "status_changed", "due_soon", "unblocked", "keyword", "reassigned", "due_changed",
		"stage_changed", "requested", "approved", "rejected", "overdue", "payment_received", "imported", "captured", "received":
		return kind
	}
	return ""
}

// objectOf is the record an event is about: lead in crm.lead.assigned.
func objectOf(eventType string) string {
	parts := strings.Split(eventType, ".")
	if len(parts) < 3 {
		return ""
	}
	return parts[len(parts)-2]
}

// firstLine is the detail a leave event carries before its reason, if any.
func firstLine(body string) string {
	line, _, _ := strings.Cut(body, "\n")
	return strings.TrimSpace(line)
}

// days reads a leave's dates, 2026-12-04/2026-12-06, as "Dec 4 – Dec 6", or
// one day when both are the same.
func (c emailCopy) days(value string) string {
	from, to, found := strings.Cut(value, "/")
	if !found || from == to {
		return c.date(from)
	}
	return c.date(from) + " – " + c.date(to)
}

// money reads an amount and its currency, "1250.5 USD", as "1,250.50 USD".
func money(value string) string {
	amount, currency, _ := strings.Cut(strings.TrimSpace(value), " ")
	number, err := strconv.ParseFloat(amount, 64)
	if err != nil {
		return value
	}
	whole := fmt.Sprintf("%.2f", math.Abs(number))
	integer, cents, _ := strings.Cut(whole, ".")
	var grouped strings.Builder
	for i, digit := range integer {
		if i > 0 && (len(integer)-i)%3 == 0 {
			grouped.WriteByte(',')
		}
		grouped.WriteRune(digit)
	}
	out := grouped.String() + "." + cents
	if number < 0 {
		out = "-" + out
	}
	if currency != "" {
		out += " " + currency
	}
	return out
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
	case "stage_changed", "imported", "captured", "received":
		status = body
	case "requested", "approved", "rejected":
		status = c.days(firstLine(body))
	case "overdue", "payment_received":
		status = money(body)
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
	if kind == "rejected" {
		// A declined leave quotes the reason under its dates.
		_, reason, _ := strings.Cut(body, "\n")
		body = reason
	} else if kind != "mentioned" && kind != "commented" && kind != "keyword" {
		return ""
	}
	runes := []rune(strings.TrimSpace(body))
	if len(runes) > 240 {
		return string(runes[:239]) + "…"
	}
	return string(runes)
}

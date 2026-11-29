package api

import (
	"errors"
	"fmt"
	"html/template"
	"net/http"

	"github.com/voxire/onion/internal/modules/notifications/internal/application"
	"github.com/voxire/onion/internal/platform/config"
	"github.com/voxire/onion/internal/platform/logger"
)

// UnsubscribePath is where "stop emails like this" links land.
const UnsubscribePath = "/hub/notification/v1/unsubscribe"

// UnsubscribePage serves the page behind a "stop emails like this" link.
// Opening the link only asks; the change happens on the button's POST, so
// mail scanners that follow links do not unsubscribe anyone.
type UnsubscribePage struct {
	service *application.Service
}

func NewUnsubscribePage(service *application.Service) *UnsubscribePage {
	return &UnsubscribePage{service: service}
}

type unsubscribeCopy struct {
	Title, Ask, Button, DoneTitle, Done, InvalidTitle, Invalid, Settings string
}

var unsubscribeCopies = map[string]unsubscribeCopy{
	"en": {
		Title:        "Stop these emails?",
		Ask:          "You will no longer get emails when %s. You will still see it in RTYLR.",
		Button:       "Stop these emails",
		DoneTitle:    "Emails stopped",
		InvalidTitle: "This link has expired",
		Done:         "You will no longer get emails when %s.",
		Invalid:      "You can still change which emails you get in your notification settings.",
		Settings:     "Notification settings",
	},
	"ar": {
		Title:        "إيقاف هذه الرسائل؟",
		Ask:          "لن تصلك رسائل عندما %s. سيبقى ظاهرًا في RTYLR.",
		Button:       "إيقاف هذه الرسائل",
		DoneTitle:    "تم إيقاف الرسائل",
		InvalidTitle: "انتهت صلاحية الرابط",
		Done:         "لن تصلك رسائل بعد الآن عندما %s.",
		Invalid:      "انتهت صلاحية هذا الرابط. يمكنك تغيير الرسائل من إعدادات الإشعارات.",
		Settings:     "إعدادات الإشعارات",
	},
	"fr": {
		Title:        "Ne plus recevoir ces e-mails ?",
		Ask:          "Vous ne recevrez plus d’e-mail quand %s. Vous le verrez toujours dans RTYLR.",
		Button:       "Ne plus recevoir ces e-mails",
		DoneTitle:    "E-mails arrêtés",
		InvalidTitle: "Ce lien a expiré",
		Done:         "Vous ne recevrez plus d’e-mail quand %s.",
		Invalid:      "Ce lien a expiré. Vous pouvez modifier vos e-mails dans vos paramètres de notification.",
		Settings:     "Paramètres de notification",
	},
}

var unsubscribeTemplate = template.Must(template.New("unsubscribe").Parse(`<!doctype html>
<html lang="{{.Lang}}" dir="{{.Dir}}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<meta name="robots" content="noindex" />
<title>{{.Copy.Title}}</title>
<style>
  :root { color-scheme: light dark; }
  body { margin: 0; font: 16px/1.6 -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "IBM Plex Sans Arabic", Tahoma, Arial, sans-serif; background: #f4f4f4; color: #131313; }
  main { max-width: 460px; margin: 12vh auto; padding: 32px 28px; background: #fff; border: 1px solid #e6e6e6; border-radius: 16px; }
  h1 { margin: 0 0 12px; font-size: 22px; }
  p { margin: 0 0 18px; color: #3d3d3d; }
  button { font: inherit; font-weight: 600; border: 0; border-radius: 10px; padding: 12px 20px; background: #131313; color: #fff; cursor: pointer; }
  a { color: #131313; }
  @media (prefers-color-scheme: dark) {
    body { background: #0a0a0a; color: #f0f0ee; }
    main { background: #161616; border-color: #2a2a2a; }
    p { color: #c9c9c6; }
    button { background: #f0f0ee; color: #131313; }
    a { color: #f0f0ee; }
  }
</style>
</head>
<body>
<main>
  <h1>{{.Heading}}</h1>
  <p>{{.Message}}</p>
  {{if .Token}}<form method="post"><input type="hidden" name="token" value="{{.Token}}" /><button type="submit">{{.Copy.Button}}</button></form>{{end}}
  <p style="margin-top:18px;"><a href="{{.SettingsURL}}">{{.Copy.Settings}}</a></p>
</main>
</body>
</html>`))

type unsubscribeView struct {
	Lang, Dir, Heading, Message, Token, SettingsURL string
	Copy                                            unsubscribeCopy
}

func (p *UnsubscribePage) render(w http.ResponseWriter, status int, language, heading, message, token string) {
	c, ok := unsubscribeCopies[language]
	if !ok {
		language, c = "en", unsubscribeCopies["en"]
	}
	dir := "ltr"
	if language == "ar" {
		dir = "rtl"
	}
	if heading == "" {
		heading = c.Title
	}
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	w.Header().Set("Cache-Control", "no-store")
	w.Header().Set("Referrer-Policy", "no-referrer")
	w.Header().Set("X-Frame-Options", "DENY")
	w.Header().Set("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'")
	w.WriteHeader(status)
	_ = unsubscribeTemplate.Execute(w, unsubscribeView{
		Lang: language, Dir: dir, Heading: heading, Message: message, Token: token,
		SettingsURL: config.HubAppURL + "/settings/notifications", Copy: c,
	})
}

func (p *UnsubscribePage) invalid(w http.ResponseWriter, err error) {
	status := http.StatusNotFound
	if !errors.Is(err, application.ErrUnsubscribeLink) {
		status = http.StatusInternalServerError
	}
	c := unsubscribeCopies["en"]
	p.render(w, status, "en", c.InvalidTitle, c.Invalid, "")
}

// Show asks before turning anything off.
func (p *UnsubscribePage) Show(w http.ResponseWriter, r *http.Request) {
	token := r.URL.Query().Get("token")
	u, language, err := p.service.UnsubscribeTarget(r.Context(), token)
	if err != nil {
		if !errors.Is(err, application.ErrUnsubscribeLink) {
			logger.Ctx(r.Context()).Error("unsubscribe page failed", logger.Error(err))
		}
		p.invalid(w, err)
		return
	}
	c := unsubscribeCopies[language]
	if c.Ask == "" {
		language, c = "en", unsubscribeCopies["en"]
	}
	p.render(w, http.StatusOK, language, "", fmt.Sprintf(c.Ask, application.EventLabel(language, u.EventType)), token)
}

// Confirm turns the email off.
func (p *UnsubscribePage) Confirm(w http.ResponseWriter, r *http.Request) {
	r.Body = http.MaxBytesReader(w, r.Body, 4096)
	if err := r.ParseForm(); err != nil {
		p.invalid(w, application.ErrUnsubscribeLink)
		return
	}
	u, language, err := p.service.Unsubscribe(r.Context(), r.PostForm.Get("token"))
	if err != nil {
		if !errors.Is(err, application.ErrUnsubscribeLink) {
			logger.Ctx(r.Context()).Error("unsubscribe failed", logger.Error(err))
		}
		p.invalid(w, err)
		return
	}
	c := unsubscribeCopies[language]
	if c.Done == "" {
		language, c = "en", unsubscribeCopies["en"]
	}
	p.render(w, http.StatusOK, language, c.DoneTitle, fmt.Sprintf(c.Done, application.EventLabel(language, u.EventType)), "")
}

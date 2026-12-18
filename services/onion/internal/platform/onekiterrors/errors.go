package onekiterrors

import "net/http"

const PermissionDeniedMessage = "You don't have permission to access this resource"

// Error is the HTTP error type handlers return. The generated onekit server
// reads HTTPStatusCode, PublicMessage, and PublicDetails through interfaces,
// so this package carries no runtime dependency on onekit itself.
type Error struct {
	statusCode int
	message    string
	details    map[string]any
}

func (e *Error) Error() string {
	return e.message
}

func (e *Error) HTTPStatusCode() int {
	return e.statusCode
}

func (e *Error) GetMessage() string {
	return e.message
}

func (e *Error) GetStatusCode() int32 {
	return int32(e.statusCode)
}

// PublicMessage is the message safe to send to the client; the generated
// server prefers it over Error() when present.
func (e *Error) PublicMessage() string {
	return e.message
}

// PublicDetails returns optional structured fields safe to serialize alongside
// message in JSON error responses.
func (e *Error) PublicDetails() map[string]any {
	if len(e.details) == 0 {
		return nil
	}
	out := make(map[string]any, len(e.details))
	for k, v := range e.details {
		out[k] = v
	}
	return out
}

func NewError(statusCode int, message string) *Error {
	if statusCode == 0 {
		statusCode = http.StatusInternalServerError
	}
	if message == "" {
		message = http.StatusText(statusCode)
	}
	return &Error{statusCode: statusCode, message: message}
}

// PublicError keeps the historical wrapper so callers can Unwrap to the
// concrete *Error when asserting with errors.As.
type PublicError struct {
	err *Error
}

func (e *PublicError) Error() string {
	return e.err.Error()
}

func (e *PublicError) HTTPStatusCode() int {
	return e.err.HTTPStatusCode()
}

func (e *PublicError) PublicMessage() string {
	return e.err.GetMessage()
}

func (e *PublicError) PublicDetails() map[string]any {
	return e.err.PublicDetails()
}

func (e *PublicError) Unwrap() error {
	return e.err
}

func New(statusCode int, message string) error {
	return &PublicError{err: NewError(statusCode, message)}
}

func NewWithDetails(statusCode int, message string, details map[string]any) error {
	base := NewError(statusCode, message)
	if len(details) > 0 {
		base.details = make(map[string]any, len(details))
		for k, v := range details {
			base.details[k] = v
		}
	}
	return &PublicError{err: base}
}

func PermissionDenied() error {
	return New(http.StatusForbidden, PermissionDeniedMessage)
}

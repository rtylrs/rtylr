INSERT IGNORE INTO oauth_clients (id, name, redirect_uris, scopes, is_public) VALUES
('rtylr-connector', 'rtylr connector', '["https://claude.ai/api/mcp/auth_callback","https://claude.com/api/mcp/auth_callback","http://localhost/callback","http://127.0.0.1/callback"]', 'flow:read crm:read finance:read erp:read pos:read', 1);

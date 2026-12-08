import SwiftUI

// The Mac's Bots and Connections, from Settings (IntegrationsProtocol.swift). Each call asks the
// machine `link` and hands back what it says after; a refusal is shown in the Mac's own words.
// Nothing typed for a credential is kept here: it goes in the request and the caller clears it.

extension AppModel {
    // MARK: Bots

    func loadBots(on link: HostLink, done: @escaping (BotsList) -> Void) {
        request(.bots, on: link) { reply in
            if case .bots(_, let list) = reply { done(list) }
        }
    }

    /// `done` gets the list after, or nil when the Mac refused (said here).
    func botAction(_ action: BotAction, on link: HostLink, done: @escaping (BotsList?) -> Void) {
        request(.botAction(action), on: link) { [weak self] reply in
            switch reply {
            case .bots(_, let list): done(list)
            case .error(_, _, let text): self?.show(text, error: true); done(nil)
            default: done(nil)
            }
        }
    }

    /// Check a credential, or (`checkId` alone) how a check that waits stands. A refusal comes
    /// back as the reply's `error`, for the page to show beside the field.
    func checkBot(platform: String?, secret: String?, endpoint: String?, checkId: String? = nil, on link: HostLink,
                  done: @escaping (BotCheckReply) -> Void) {
        request(.botCheck(platform: platform, secret: secret, endpoint: endpoint, checkId: checkId), on: link) { reply in
            switch reply {
            case .botCheck(_, let check): done(check)
            case .error(_, _, let text): done(BotCheckReply(checkId: checkId ?? "", error: text))
            default: done(BotCheckReply(checkId: checkId ?? "", error: "\(link.name) didn't answer."))
            }
        }
    }

    func addBots(checkId: String, remoteIds: [String], name: String, model: String?, remoteId: String?, on link: HostLink,
                 done: @escaping (Result<BotsList, AppError>) -> Void) {
        request(.botAdd(checkId: checkId, remoteIds: remoteIds, name: name, model: model, remoteId: remoteId), on: link) { reply in
            switch reply {
            case .bots(_, let list): done(.success(list))
            case .error(_, _, let text): done(.failure(AppError(text)))
            default: done(.failure(AppError("\(link.name) didn't answer.")))
            }
        }
    }

    func hireBot(_ hire: BotHire, on link: HostLink, done: @escaping (Result<BotsList, AppError>) -> Void) {
        request(.botHire(hire), on: link) { reply in
            switch reply {
            case .bots(_, let list): done(.success(list))
            case .error(_, _, let text): done(.failure(AppError(text)))
            default: done(.failure(AppError("\(link.name) didn't answer.")))
            }
        }
    }

    // MARK: Connections

    func loadConnections(on link: HostLink, done: @escaping (ConnectionsList) -> Void) {
        request(.connections, on: link) { reply in
            if case .connections(_, let list) = reply { done(list) }
        }
    }

    func loadCatalog(on link: HostLink, done: @escaping (ConnectionCatalog) -> Void) {
        request(.connectionCatalog, on: link) { reply in
            if case .connectionCatalog(_, let catalog) = reply { done(catalog) }
        }
    }

    /// `done` gets the list after, or the Mac's words when it refused.
    func connectionAction(_ action: ConnectionAction, on link: HostLink,
                          done: @escaping (Result<ConnectionsList, AppError>) -> Void) {
        request(.connectionAction(action), on: link) { reply in
            switch reply {
            case .connections(_, let list): done(.success(list))
            case .error(_, _, let text): done(.failure(AppError(text)))
            default: done(.failure(AppError("\(link.name) didn't answer.")))
            }
        }
    }

    /// Asks `link` for a listed server's logo, a bot's picture or a character, for `IconStore`.
    func integrationIcon(integration: String? = nil, bot: String? = nil, pal: Int? = nil, on link: HostLink)
        -> (@escaping (IconReply?) -> Void) -> Void {
        { [weak self] done in
            guard let self else { return done(nil) }
            self.request(.integrationIcon(integration: integration, bot: bot, pal: pal), on: link) { reply in
                if case .icon(_, let icon) = reply { done(icon) } else { done(nil) }
            }
        }
    }
}

/// What the Mac said when it refused, as an error to show.
struct AppError: Error, Hashable {
    var message: String
    init(_ message: String) { self.message = message }
}

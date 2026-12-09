//! What the HTTP API and the CLI ask of the multiplexer: one match on [`Api`],
//! answered here in the same order as every other change.

use std::sync::Arc;

use super::{Api, AskReply, Daemon, SAVE_DEBOUNCE, now_ms};
use arugula_core::{Intent, Role};
use arugula_proto::{PaneId, ServerMsg, ask::AskKind};
use tokio::time::Instant;
use tracing::info;

impl Daemon {
    pub(super) fn api(&mut self, api: Api) {
        match api {
            Api::RoleOn(who, pane, reply) => {
                let r = if who.is_owner() {
                    Some((Role::Owner, None))
                } else if self.is_presence(pane) {
                    self.presence_role(&who).map(|r| (r, None))
                } else {
                    self.session_of(pane).filter(|_| self.readable(&who, pane)).and_then(|s| {
                        let role = self.config.acl.role(&who, s)?;
                        Some((role, self.config.acl.floor(&who, s, pane)))
                    })
                };
                let _ = reply.send(r);
            }
            Api::MayDrive(who, pane, reply) => {
                let _ = reply.send(self.may_drive_here(&who, pane));
            }
            Api::Readers(reply) => {
                self.settle_closed();
                let _ = reply.send(self.readers());
            }
            Api::InviteTo(session, pane, reply) => {
                let r = match self.mux.session(session) {
                    Err(_) => Err(format!("no session ${session}")),
                    Ok(s) => {
                        let panes: Vec<PaneId> =
                            s.tabs.iter().filter_map(|t| self.mux.tab(*t).ok()).flat_map(|t| t.root.panes()).collect();
                        let name = s.name.clone();
                        match pane {
                            Some(p) if panes.contains(&p) => Ok((p, name)),
                            Some(p) => Err(format!("%{p} isn't in {name}")),
                            None => panes.first().map(|p| (*p, name.clone())).ok_or(format!("{name} has no panes")),
                        }
                    }
                };
                let _ = reply.send(r);
            }
            Api::Trust(pane, to, minutes, reply) => {
                let here = self.machine_of(pane).is_none() && !self.blocks.contains_key(&pane);
                let ok = here && !self.config.people.is_team();
                if ok {
                    self.trust_with(pane, &to, minutes);
                    self.broadcast();
                }
                let _ = reply.send(ok);
            }
            Api::Tell(who, message) => self.tell(&who, ServerMsg::Notice { message }),
            Api::Trusted(reply) => {
                let now = now_ms();
                let mut live: Vec<(PaneId, String, u64)> = self
                    .trust
                    .iter()
                    .filter(|(_, until)| **until > now)
                    .map(|((p, to), u)| (*p, to.clone(), *u))
                    .collect();
                live.sort();
                let _ = reply.send(live);
            }
            Api::Scope(who, session, reply) => {
                let _ = reply.send(self.scope(&who, session));
            }
            Api::SessionEnds(session, reply) => {
                let ends = self.mux.session(session).ok().map(|s| {
                    s.tabs
                        .iter()
                        .filter_map(|t| self.mux.tab(*t).ok())
                        .flat_map(|t| t.root.panes())
                        .filter_map(|p| self.panes.get(&p).map(|h| (p, h.status().end)))
                        .collect()
                });
                let _ = reply.send(ends);
            }
            Api::Panes(reply) => {
                let _ = reply.send(self.summaries());
            }
            Api::Sessions(reply) => {
                let _ = reply.send(self.mux.sessions.clone());
            }
            Api::Inferable(session, reply) => {
                let _ = reply.send(self.mux.session(session).is_ok_and(|s| s.inferable()));
            }
            Api::InferProject(session, project, repo, reply) => {
                let id = project.id.clone();
                let set = self.mux.infer_project(session, project, &repo).unwrap_or(false);
                if set {
                    info!(session, project = id, repo, "session's project inferred");
                    self.changed();
                }
                let _ = reply.send(set);
            }
            Api::DefaultProject(session, project, reply) => {
                let id = project.id.clone();
                let set = self.mux.default_project(session, project).unwrap_or(false);
                if set {
                    info!(session, project = id, "session put in the owner's default project");
                    self.changed();
                }
                let _ = reply.send(set);
            }
            Api::WorkInferable(session, reply) => {
                let _ = reply.send(self.mux.session(session).is_ok_and(|s| s.work_inferable()));
            }
            Api::InferWork(session, work, name, reply) => {
                let item = work.item.clone();
                let set = self.mux.infer_work(session, work, name).unwrap_or(false);
                if set {
                    info!(session, item, "session's card inferred");
                    self.changed();
                }
                let _ = reply.send(set);
            }
            Api::SetSessionWork(session, work, project_name, reply) => {
                let _ = reply.send(self.intent(None, Intent::SetSessionWork { session, work, project_name }));
            }
            Api::SetSessionProject(session, project, reply) => {
                let _ = reply.send(self.intent(None, Intent::SetSessionProject { session, project: Some(project) }));
            }
            Api::UnsetWork(session, reply) => {
                let unset = self.mux.unset_work(session).map_err(|e| e.to_string());
                if unset == Ok(true) {
                    info!(session, "session's card back to its branch's");
                    self.changed();
                }
                let _ = reply.send(unset.map(|_| ()));
            }
            Api::ProjectRepos(reply) => {
                let _ = reply.send(self.mux.project_repos());
            }
            Api::FollowRepo(repo, project, reply) => {
                let moved = self.mux.follow_repo(&repo, &project);
                if !moved.is_empty() {
                    info!(?moved, project = project.id, repo, "sessions' project followed their repo");
                    self.changed();
                }
                let _ = reply.send(moved);
            }
            Api::ProjectKnown(project, reply) => {
                let changed = self.mux.project_known(&project);
                if !changed.is_empty() {
                    info!(?changed, project = project.id, team = project.team, "sessions' project as control says");
                    self.changed();
                }
                let _ = reply.send(changed);
            }
            Api::SessionProjects(reply) => {
                let mut ids: Vec<String> =
                    self.mux.sessions.iter().filter_map(|s| Some(s.project.as_ref()?.id.clone())).collect();
                ids.sort();
                ids.dedup();
                let _ = reply.send(ids);
            }
            Api::Conversation(pane, reply) => {
                let id = self.meta.get(&pane).and_then(|m| m.session.as_ref());
                let _ = reply.send(id.filter(|s| s.running && s.agent == "claude").map(|s| s.id.clone()));
            }
            Api::Pane(pane, reply) => {
                let _ = reply.send(self.panes.get(&pane).cloned());
            }
            Api::Attention(pane, state, why, asks, reply) => {
                let known = self.panes.contains_key(&pane) || self.blocks.contains_key(&pane);
                // The owner dismissed it: what it waits on shows again only
                // for the next card or to-do.
                if state == arugula_proto::Attention::Idle
                    && let Some(w) = self.waits.get_mut(&pane)
                {
                    w.dismissed = true;
                }
                let why = why.as_deref().unwrap_or("set by the API");
                match asks.filter(|_| state == arugula_proto::Attention::NeedsInput) {
                    Some(what) => self.set_attention_asking(pane, why, what),
                    None => self.set_attention(pane, state, why),
                }
                let _ = reply.send(known);
            }
            Api::AttentionList(who, reply) => {
                let mut out = Vec::new();
                for (pane, state) in &self.attention {
                    if who.as_ref().is_some_and(|w| !self.readable(w, *pane)) {
                        continue;
                    }
                    let Some(reason) = self.live_reason(*pane) else { continue };
                    let session = self.session_of(*pane);
                    if session.is_none() && !self.is_presence(*pane) {
                        continue;
                    }
                    out.push(arugula_proto::api::AttentionItem { pane: *pane, session, state: *state, reason });
                }
                out.sort_by_key(|i| (i.reason.since_ms, i.pane));
                let _ = reply.send(out);
            }
            Api::Reason(pane, reply) => {
                // A block answers through its own methods, unless the daemon
                // holds the question (M35: raised on it through `Ask`).
                let block = self.blocks.contains_key(&pane) && !self.asks.contains_key(&pane);
                let _ = reply.send(self.live_reason(pane).map(|r| (r, block)));
            }
            Api::RaiseNotice(n, reply) => {
                self.raise_notice(n);
                let _ = reply.send(());
            }
            Api::ClearNotice(key, reply) => {
                let _ = reply.send(self.clear_notice(&key));
            }
            Api::Machines(reply) => {
                let _ = reply.send(self.machines.values().cloned().collect());
            }
            Api::MachineOf(pane, reply) => {
                let _ = reply.send(self.machine_of(pane).cloned());
            }
            Api::ShareMachine(pane, reply) => {
                let _ = reply.send(self.share_machine(pane));
            }
            Api::ResetMachine(id, reply) => {
                let _ = reply.send(self.reset_machine(id));
            }
            Api::Open(req, who, reply) => {
                let r = match who.filter(|w| !w.is_owner()) {
                    None => self.open_block(req),
                    Some(who) => self.guest_block(req, &who),
                };
                let _ = reply.send(r);
            }
            Api::Block(id, reply) => {
                let _ = reply.send(self.blocks.get(&id).cloned());
            }
            Api::Opened(pane, reply) => {
                let _ = reply.send(self.opened_by_agent(pane));
            }
            Api::OwnTab(pane, name, reply) => {
                let _ = reply.send(self.own_tab(pane, name));
            }
            Api::Close(pane, reply) => {
                let known = self.panes.contains_key(&pane) || self.blocks.contains_key(&pane);
                if known {
                    let _ = self.intent(None, Intent::ClosePane { pane });
                }
                let _ = reply.send(known);
            }
            Api::Run(req, reply) => {
                let _ = reply.send(self.run_command(req, false));
            }
            Api::RunAgent(req, reply) => {
                let _ = reply.send(self.run_command(req, true));
            }
            Api::AgentEnv(reply) => {
                let _ = reply.send((self.config.home.clone(), self.config.env(0)));
            }
            Api::InputBy(pane, data, by) => self.input(pane, data, Some(by)),
            #[cfg(feature = "labs")]
            Api::GuestInput { pane, client, by, data, size, reply } => {
                if !self.panes.contains_key(&pane) {
                    let _ = reply.send(Err("the pane closed".into()));
                    return;
                }
                if !self.pair.contains(&pane) {
                    match self.drivers.get(&pane) {
                        Some(d) if d.who != by.who => {
                            let _ = reply.send(Err(format!("{} is driving this pane", d.name)));
                            return;
                        }
                        Some(_) => self.typed(pane),
                        None => {
                            self.drive(pane, by.clone());
                            self.typed(pane);
                            self.guest_view(client, pane, size);
                            self.broadcast();
                        }
                    }
                }
                self.input(pane, data, Some(by.name));
                let _ = reply.send(Ok(()));
            }
            #[cfg(feature = "labs")]
            Api::GuestSize { pane, client, who, size } => {
                if self.drivers.get(&pane).is_some_and(|d| d.who == who) {
                    self.guest_view(client, pane, size);
                }
            }
            #[cfg(feature = "labs")]
            Api::GuestLeft { client, who } => {
                let before = self.drivers.len();
                self.drivers.retain(|_, d| d.who != who);
                if self.mux.release(client) {
                    self.changed();
                }
                if self.drivers.len() != before {
                    self.broadcast();
                }
            }
            Api::Cards(call) => {
                // Lent to the call, with the mux: nothing reads it meanwhile.
                if let Some(mut cards) = self.cards.take() {
                    call(&mut *cards, self);
                    self.cards = Some(cards);
                }
            }
            Api::Editors(who, reply) => {
                let entry = |id: PaneId, i: arugula_proto::PaneInfo, block: bool| {
                    let v = serde_json::json!({
                        "pane": id, "block": block, "editor": i.editor, "folder": i.cwd,
                        "project": i.project, "file": i.file, "title": i.title, "attention": i.attention,
                        "reason": i.reason, "terminal": i.kind == arugula_proto::BlockType::Terminal,
                    });
                    (id, v)
                };
                let may = |id: PaneId| who.as_ref().is_none_or(|w| self.readable(w, id));
                let mut out: Vec<(PaneId, serde_json::Value)> = self
                    .blocks
                    .iter()
                    .filter(|(id, b)| b.link().is_some() && may(**id))
                    .map(|(id, b)| entry(*id, self.block_info(*id, b), !b.detached()))
                    .collect();
                // The editors running in terminals (#1730).
                out.extend(
                    self.editors
                        .keys()
                        .filter(|id| may(**id))
                        .filter_map(|id| Some(entry(*id, self.info_of_any(*id)?, false))),
                );
                out.sort_by_key(|(id, _)| *id);
                let _ = reply.send(out.into_iter().map(|(_, v)| v).collect());
            }
            Api::EditorJoin(block, reply) => {
                let id = self.mux.reserve_pane();
                if let Some(link) = block.link() {
                    link.bind(id, self.notices.clone());
                }
                self.blocks.insert(id, block);
                // A new entry: everyone gets a whole State with it.
                self.full = true;
                self.broadcast();
                self.save_due.get_or_insert_with(|| Instant::now() + SAVE_DEBOUNCE);
                let _ = reply.send(id);
            }
            Api::EditorLeave(id) => {
                if self.blocks.get(&id).is_some_and(|b| b.detached()) {
                    self.blocks.remove(&id);
                    self.attention.remove(&id);
                    self.reasons.remove(&id);
                    self.follows.remove(&id);
                    self.full = true;
                    self.broadcast();
                }
            }
            Api::EditorAttach(pane, link, replace, reply) => {
                let r = if !self.panes.contains_key(&pane) {
                    Err(format!("no terminal %{pane} here"))
                } else if self.editors.contains_key(&pane) && !replace {
                    Err(format!("%{pane} has an editor already"))
                } else {
                    link.bind(pane, self.notices.clone());
                    // Anyone following the one before follows this one.
                    if let Some(n) = self.follows.get(&pane).map(|s| s.len() as u32) {
                        link.followers(n, true);
                    }
                    self.editors.insert(pane, link);
                    info!(pane, "an editor runs in it");
                    self.touch(pane);
                    Ok(())
                };
                let _ = reply.send(r);
            }
            Api::EditorDetach(pane, link) => {
                if self.editors.get(&pane).is_some_and(|l| Arc::ptr_eq(l, &link)) {
                    self.editors.remove(&pane);
                    self.editor_gone(pane);
                }
            }
            Api::Terminals(reply) => {
                let out = self
                    .panes
                    .iter()
                    .filter(|(id, _)| self.meta.get(id).is_none_or(|m| m.host.is_none()))
                    .map(|(id, h)| (*id, h.pid_now()))
                    .collect();
                let _ = reply.send(out);
            }
            Api::StartedBy(pane, by) => {
                if self.panes.contains_key(&pane) || self.blocks.contains_key(&pane) {
                    // An agent's: whoever stands behind that agent stands
                    // behind this too.
                    let guest = by.block.and_then(|b| self.guest_behind(b));
                    let meta = self.meta.entry(pane).or_default();
                    meta.started_by = Some(by);
                    if guest.is_some() {
                        meta.guest = guest;
                    }
                    self.touch(pane);
                }
            }
            Api::EditorApp(pane, app) => {
                if self.panes.contains_key(&pane) {
                    self.meta.entry(pane).or_default().app = Some(app);
                    self.touch(pane);
                    self.save_due.get_or_insert_with(|| Instant::now() + SAVE_DEBOUNCE);
                }
            }
            Api::SwapPolicy(pane, was, now, reply) => {
                let m = self.meta.get_mut(&pane).filter(|m| m.policy == was && self.panes.contains_key(&pane));
                let swapped = match m {
                    Some(m) => {
                        (m.policy, m.policy_set) = (now, true);
                        true
                    }
                    None => false,
                };
                if swapped {
                    self.touch(pane);
                    self.save_due.get_or_insert_with(|| Instant::now() + SAVE_DEBOUNCE);
                }
                let _ = reply.send(swapped);
            }
            Api::GuestBehind(pane, reply) => {
                let _ = reply.send(self.guest_behind(pane));
            }
            Api::Ask(pane, ask, reply) => {
                // A terminal's question comes from `arugula ask`, a hook.
                self.heard_hook(pane);
                let _ = reply.send(self.ask(pane, *ask));
            }
            Api::Holds(pane, reply) => {
                let _ = reply.send(self.asks.contains_key(&pane));
            }
            Api::AskReply(pane, id, answer, by, reply) => {
                let _ = reply.send(self.ask_reply(pane, id, answer, by));
            }
            Api::Hook(pane, hook) => self.hook(pane, &hook),
            Api::TakeTagged(pane, hook, reply) => {
                let _ = reply.send(self.take_tagged(pane, &hook));
            }
            Api::LastTools(reply) => {
                let _ = reply.send(self.last_tools.clone());
            }
            Api::Live(pane, live, pid) => {
                let changed = match live {
                    Some(v) if self.panes.contains_key(&pane) || self.blocks.contains_key(&pane) => {
                        match pid {
                            Some(pid) => self.live_pid.insert(pane, pid),
                            None => self.live_pid.remove(&pane),
                        };
                        self.live.insert(pane, v.clone()) != Some(v)
                    }
                    Some(_) => false,
                    None => {
                        self.live_pid.remove(&pane);
                        self.live.remove(&pane).is_some()
                    }
                };
                if changed {
                    self.mark(pane);
                }
            }
            Api::Inbox(pane, hook, reply) => {
                self.hook(pane, &hook);
                let acks = hook[arugula_proto::api::HOOK_ACKS] == true;
                let _ = reply.send(self.wait_inbox(pane, acks));
            }
            Api::FollowUpAck(pane, id, reply) => {
                let _ = reply.send(self.queued.ack(pane, id));
            }
            Api::InboxGone(pane, token) => {
                if self.inbox.get(&pane).is_some_and(|w| w.token == token) {
                    self.inbox.remove(&pane);
                    self.touch(pane);
                }
            }
            Api::Deaf(pane, reply) => {
                let deaf = self.panes.get(&pane).is_some_and(|p| self.deaf(p));
                let _ = reply.send(deaf);
            }
            Api::FollowupTurn(pane, tag, turn) => {
                self.config.followups.turn(pane, &tag, turn);
            }
            Api::FollowupFailed(pane, tags, why) => {
                if !tags.is_empty() {
                    self.config.followups.failed(pane, &tags, &why);
                }
            }
            Api::FollowUp(pane, text, by, tag, reply) => {
                let _ = reply.send(self.follow_up(pane, text, by, tag));
            }
            Api::HeldDeliver(pane, reply) => {
                let text = self.queued.deliver_held(pane, &*self.config.followups);
                self.refresh_held(pane);
                let _ = reply
                    .send(text.ok_or_else(|| format!("%{pane} holds no mention (it was delivered, or dismissed)")));
            }
            Api::HeldDrop(pane, reply) => {
                let n = self.queued.drop_held(pane);
                self.refresh_held(pane);
                let _ = reply.send(n);
            }
            Api::WaitsOn(pane, id, what, reply) => {
                let _ = reply.send(self.waits_on(pane, id, what));
            }
            Api::WaitsSettled(id, reply) => {
                self.waits_settled(&id);
                let _ = reply.send(());
            }
            Api::SilenceTagged(pane, on, reply) => {
                // A terminal's Claude Code, or an agent block's session
                // (#1070): both are mentioned by name.
                let known =
                    self.panes.contains_key(&pane) || self.blocks.get(&pane).is_some_and(|b| b.kind().prompted());
                if known {
                    if on {
                        self.tagged_off.remove(&pane);
                    } else {
                        self.tagged_off.insert(pane);
                    }
                    self.mark(pane);
                }
                let _ = reply.send(known);
            }
            Api::Answered(pane, by, id, how, headline) => self.record_answer(pane, &by, &id, &how, &headline),
            Api::Who(who, reply) => {
                let _ = reply.send(self.driver_of(&who));
            }
            Api::AskWithdraw(pane, id, token) => {
                let open = self.asks.get(&pane).is_some_and(|a| {
                    id.as_ref().is_none_or(|id| *id == a.ask.id) && token.is_none_or(|t| t == a.token)
                });
                if open && let Some(a) = self.asks.remove(&pane) {
                    info!(pane, id = a.ask.id, "question withdrawn");
                    let _ = a.reply.send((AskReply::Withdrawn, None));
                    if a.ask.kind == AskKind::Permission && token.is_none() {
                        // Its hook was stopped: "No" or Esc in the terminal.
                        self.terminal_answered(pane, &a.ask, "denied in the terminal");
                    }
                    self.after_ask(pane);
                }
            }
        }
    }
}

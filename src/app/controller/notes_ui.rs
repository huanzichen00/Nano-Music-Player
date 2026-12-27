use crate::{
    app::notes::{self, Notebook},
    ui::{AppWindow, NoteEdit, Notes},
};
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, io, path::Path};

pub(super) fn connect(ui: &AppWindow, directory: &Path) {
    let view = ui.global::<Notes>();
    let book = RefCell::new(Notebook::new(directory));
    view.on_destination(|text, pos, key| notes::destination(&text, pos, &key));
    view.on_indent(|text, anchor, cursor, remove| {
        let (body, anchor, cursor) = notes::indent(&text, anchor, cursor, remove);
        NoteEdit {
            body: body.into(),
            anchor,
            cursor,
        }
    });
    view.on_exit_command(|text, pos, command| {
        let pos = pos.max(0) as usize;
        if let Some(prefix) = text
            .get(..pos)
            .and_then(|s| s.strip_suffix(command.as_str()))
        {
            return format!("{prefix}{}", &text[pos..]).into();
        }
        text
    });
    let weak = ui.as_weak();
    view.on_action(move |action, arg| {
        if let Some(ui) = weak.upgrade() {
            let view = ui.global::<Notes>();
            view.set_error("".into());
            if let Err(error) = handle(&mut book.borrow_mut(), &view, &action, &arg) {
                view.set_error(error.to_string().into());
            }
        }
    });
    let weak = ui.as_weak();
    ui.window().on_close_requested(move || {
        if let Some(ui) = weak.upgrade()
            && ui.global::<Notes>().get_active()
            && !ui.invoke_finish_notes()
        {
            return CloseRequestResponse::KeepWindowShown;
        }
        CloseRequestResponse::HideWindow
    });
}

fn handle(book: &mut Notebook, view: &Notes, action: &str, arg: &str) -> io::Result<()> {
    let current = view.get_current();
    let mut select = String::new();
    let mut index = view.get_selected() as usize;
    match action {
        "start" => {
            view.set_active(true);
            index = 0;
        }
        "up" => {
            let Some(folder) = book.up() else {
                view.set_active(false);
                return Ok(());
            };
            select = folder;
        }
        "new" | "rename" => {
            select = book.name((action == "rename").then_some(current.as_str()), arg)?;
        }
        "trash" => book.trash(&current)?,
        "open" => {
            if current.is_empty() {
                return Ok(());
            }
            if let Some(body) = book.open(&current)? {
                view.set_body(body.into());
                view.set_mode("edit".into());
                return Ok(());
            }
            index = 0;
        }
        "save" => return book.save(arg),
        "done" => book.save(arg)?,
        "discard" => {}
        _ => return Ok(()),
    }
    view.set_mode("list".into());
    view.set_body("".into());
    let result = book.refresh();
    index = book
        .entries
        .iter()
        .position(|s| s == &select)
        .unwrap_or(index)
        .min(book.entries.len().saturating_sub(1));
    view.set_entries(ModelRc::new(VecModel::from(
        book.entries
            .iter()
            .map(|s| s.as_str().into())
            .collect::<Vec<_>>(),
    )));
    view.set_selected(index as i32);
    view.set_folder(book.title().into());
    result?;
    if action == "new" && !select.ends_with('/') && view.get_current() == select.as_str() {
        handle(book, view, "open", "")?;
    }
    Ok(())
}

import Language
import LeanTarget

def main : IO Unit := do
  let files ← System.FilePath.readDir "models"
  let domains := files.filter fun f => f.path.extension == some "domain"
  if domains.isEmpty then throw (IO.userError "No domain declarations in models/")
  for file in domains do
    let text ← IO.FS.readFile file.path
    match Verified.parse text with
    | .error message => throw (IO.userError s!"{file.path}: {message}")
    | .ok m =>
      unless file.fileName == m.name ++ ".domain" do
        throw (IO.userError s!"{file.path}: expected file name {m.name}.domain")
      IO.FS.writeFile s!"staging/{m.name}.lean" (LeanTarget.render m)

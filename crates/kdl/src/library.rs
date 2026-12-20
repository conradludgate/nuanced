//! The library is a source of ordinary, editable project documents.
//! Only the chosen template and its reachable templates cross this boundary.
use super::*;

#[derive(Default, Debug, Clone)]
pub(crate) struct Imports {
    pub definitions: BTreeMap<String, Arc<Definition>>,
    pub layouts: BTreeMap<String, Layout>,
    pub files: BTreeMap<PathBuf, String>,
}

pub struct Library(Project);

impl Library {
    pub fn builtin() -> Result<Self> {
        Self::from_files([
            (
                PathBuf::from("templates.kdl"),
                include_str!("../library/templates.kdl").to_owned(),
            ),
            (
                PathBuf::from("defaults.kdl"),
                include_str!("../library/defaults.kdl").to_owned(),
            ),
        ])
    }

    // r[impl creation.library]
    pub fn open(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        let mut paths = vec![];
        files(dir, &mut paths)?;
        let mut input = Vec::new();
        for path in paths {
            input.push((
                path.strip_prefix(dir)?.to_owned(),
                fs::read_to_string(&path).with_context(|| path.display().to_string())?,
            ));
        }
        Self::from_files(input)
    }

    fn from_files(input: impl IntoIterator<Item = (PathBuf, String)>) -> Result<Self> {
        let mut sources = Sources::default();
        // Use the normal project resolver for references, paths, defaults and cycles.
        sources.replace(
            ".library".into(),
            "nuanced draft-1\nmodel library {}\n".into(),
        )?;
        for (path, text) in input {
            let doc = parse(&text).with_context(|| path.display().to_string())?;
            let mut selected = String::from("nuanced draft-1\n");
            for n in doc.nodes().iter().skip(1) {
                if matches!(n.name().value(), "template" | "template-layout") {
                    let span = n.span();
                    selected.push_str(&text[span.offset()..span.offset() + span.len()]);
                    selected.push('\n');
                }
            }
            sources.replace(path, selected)?;
        }
        let project = Project::load(Path::new(""), sources, None)?;
        ensure!(
            !project.catalogue()?.is_empty(),
            "No templates found in this folder"
        );
        let issues = project.issues();
        ensure!(issues.is_empty(), "{}", issues.join("\n"));
        Ok(Self(project))
    }

    pub fn catalogue(&self) -> Result<Vec<Template>> {
        self.0.catalogue()
    }

    fn imports(&self, project: &Project, template: &str) -> Result<Imports> {
        let model = self
            .0
            .models
            .get(&format!("@{template}"))
            .context("Unknown library template")?;
        let mut imports = Imports::default();
        let names = model
            .nodes
            .values()
            .filter_map(|n| n.template.as_ref())
            .collect::<BTreeSet<_>>();
        for name in names {
            save::artifact_name(name)?;
            let scope = format!("@{name}");
            let def = self
                .0
                .catalog
                .definition(&scope)
                .context("Unknown dependency")?;
            if let Some(local) = project.catalog.definition(&scope) {
                ensure!(
                    local == def,
                    "Template {name} differs from the project. Use the project entry or rename the library template."
                );
                continue;
            }
            imports.definitions.insert(scope.clone(), Arc::clone(def));
            imports
                .layouts
                .insert(scope, self.0.originals[&format!("@{name}")].clone());
            for (path, doc) in &self.0.files.syntax {
                for n in doc.nodes().iter().skip(1) {
                    if key(n)? != name {
                        continue;
                    }
                    let kind = if n.name().value() == "template" {
                        "template"
                    } else {
                        "layout"
                    };
                    let dest = project.root.join(format!("{name}.{kind}.kdl"));
                    ensure!(
                        !project.files.text.contains_key(&dest) && !dest.try_exists()?,
                        "{} already exists",
                        dest.display()
                    );
                    let span = n.span();
                    let text = imports
                        .files
                        .entry(dest)
                        .or_insert_with(|| "nuanced \"draft-1\"\n".into());
                    text.push_str(
                        &self.0.files.text[path][span.offset()..span.offset() + span.len()],
                    );
                    text.push('\n');
                }
            }
        }
        Ok(imports)
    }
}

impl Project {
    // r[impl creation.blank]
    pub fn create(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        ensure!(!root.as_os_str().is_empty(), "Enter a project directory");
        if !root.try_exists()? {
            fs::create_dir_all(root)?;
        }
        ensure!(
            fs::read_dir(root)?.next().is_none(),
            "Choose a new or empty project directory"
        );
        let initial = BTreeMap::from([
            (
                root.join("model.kdl"),
                "nuanced \"draft-1\"\nmodel system {\n}\n".to_owned(),
            ),
            (
                root.join("view-overview.kdl"),
                "nuanced \"draft-1\"\nlayout overview model=system {\n}\n".to_owned(),
            ),
        ]);
        storage::publish(root, &BTreeMap::new(), &initial)?;
        Self::open(root)
    }

    // r[impl creation.place]
    pub fn insert_at(
        &mut self,
        edit: ModelEdit,
        at: Point,
        library: Option<&Library>,
    ) -> Result<()> {
        ensure!(layouts::valid_point(at), "Invalid drop coordinates");
        let imports = match (&edit, library) {
            (
                ModelEdit::Add {
                    template: Some(t), ..
                },
                Some(source),
            ) => source.imports(self, t)?,
            (ModelEdit::Primitive { .. } | ModelEdit::Add { .. }, None) => Imports::default(),
            _ => bail!("Expected a component or library template"),
        };
        self.apply_edit(edit, Some(at), imports)
    }
}

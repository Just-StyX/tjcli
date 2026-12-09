use clap::Parser;
use dialoguer::{Confirm, Input, Select};
use std::error::Error;

use tjcli::{run, AiAgent, DatabaseChoice, TclConfig};

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().collect();

    let final_config = if args.len() == 1 {
        println!("\x1b[36m\x1b[1m⚙️  Entering Interactive Project Scaffolder Mode...\x1b[0m\n");

        let artifact_id: String = Input::new()
            .with_prompt("📁 Enter your Project Folder / Artifact ID")
            .with_initial_text("thymeleafDemo")
            .interact_text()?;

        let group_id: String = Input::new()
            .with_prompt("📦 Enter your Java Package Group ID")
            .with_initial_text("jsl.group")
            .interact_text()?;

        let app_name: String = Input::new()
            .with_prompt("🏷️  Enter your Application Name")
            .with_initial_text("thymeleaf-demo-app")
            .interact_text()?;

        let java_version: String = Input::new()
            .with_prompt("☕ Enter Target Java Version")
            .with_initial_text("25")
            .interact_text()?;

        let node_version: String = Input::new()
            .with_prompt("🟢 Enter Target Node.js Version")
            .with_initial_text("26.1.0")
            .interact_text()?;

        let port: u16 = Input::new()
            .with_prompt("🔌 Enter Server Port Local Binding")
            .with_initial_text("8080")
            .interact_text()?;

        let db_options = [
            DatabaseChoice::Postgres,
            DatabaseChoice::H2,
            DatabaseChoice::None,
        ];
        let db_labels: Vec<&str> = db_options.iter().map(|d| d.label()).collect();
        let db_idx = Select::new()
            .with_prompt("🗄️  Select Database Backend")
            .items(&db_labels)
            .default(0)
            .interact()?;
        let db = db_options[db_idx];

        let with_security = Confirm::new()
            .with_prompt("🔒 Include Spring Security Whitelisting?")
            .default(true)
            .interact()?;

        let with_htmx = Confirm::new()
            .with_prompt("⚡ Include HTMX + Thymeleaf Layout Dialect (with CSRF headers)?")
            .default(false)
            .interact()?;

        let agent_options = [
            AiAgent::None,
            AiAgent::Claude,
            AiAgent::Cursor,
            AiAgent::Copilot,
            AiAgent::Windsurf,
            AiAgent::All,
        ];
        let agent_labels: Vec<&str> = agent_options.iter().map(|a| a.label()).collect();
        let agent_idx = Select::new()
            .with_prompt("🤖 Select AI Coding Agent Configuration")
            .items(&agent_labels)
            .default(0)
            .interact()?;
        let ai_agent = agent_options[agent_idx];

        let git_init = Confirm::new()
            .with_prompt("🌿 Initialize Git repository on branch 'main'?")
            .default(true)
            .interact()?;

        let build_image = Confirm::new()
            .with_prompt("🐳 Compile into an OCI Docker Container Image automatically?")
            .default(false)
            .interact()?;

        let (image_name, registry) = if build_image {
            let custom_img: String = Input::new()
                .with_prompt("🏷️  Custom OCI Image Name (leave blank for default)")
                .allow_empty(true)
                .interact_text()?;
            let custom_reg: String = Input::new()
                .with_prompt("🌐 Container Registry Prefix (e.g. ghcr.io/user, leave blank for local)")
                .allow_empty(true)
                .interact_text()?;

            (
                if custom_img.trim().is_empty() {
                    None
                } else {
                    Some(custom_img)
                },
                if custom_reg.trim().is_empty() {
                    None
                } else {
                    Some(custom_reg)
                },
            )
        } else {
            (None, None)
        };

        TclConfig {
            artifact_id,
            group_id,
            java_version,
            app_name,
            node_version,
            port,
            with_security,
            db,
            with_htmx,
            ai_agent,
            git_init,
            build_image,
            image_name,
            registry,
            skip_npm: false,
        }
    } else {
        TclConfig::parse()
    };

    run(final_config)?;
    Ok(())
}
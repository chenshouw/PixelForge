import { useEffect, useState } from 'react';
import { JobPanel } from '../components/panels/JobPanel';
import { RecipePanel } from '../components/panels/RecipePanel';
import { useJob } from '../hooks/useJob';
import { useIpc } from '../hooks/useIpc';
import { useRecipeStore } from '../store/recipes';

export function BatchView() {
  const ipc = useIpc();
  const { jobs, submitBatch, cancel } = useJob();
  const recipes = useRecipeStore((state) => state.recipes);
  const setRecipes = useRecipeStore((state) => state.setRecipes);
  const [recipeId, setRecipeId] = useState('');
  const [inputs, setInputs] = useState('');
  const [message, setMessage] = useState('');

  useEffect(() => {
    void ipc.listRecipes().then(setRecipes).catch((error: unknown) => {
      setMessage(error instanceof Error ? error.message : String(error));
    });
  }, [ipc, setRecipes]);

  return (
    <section className="view">
      <header className="view-header">
        <div>
          <h2>批量处理</h2>
          <p className="muted">配方套用、规则预览与任务监控</p>
        </div>
      </header>
      <div className="workspace">
        <div className="canvas-column">
          <label className="field">
            配方
            <select value={recipeId} onChange={(event) => setRecipeId(event.target.value)}>
              <option value="">请选择配方</option>
              {recipes.map((recipe) => (
                <option key={recipe.id} value={recipe.id}>{recipe.name}</option>
              ))}
            </select>
          </label>
          <label className="field">
            输入文件（每行一个路径）
            <textarea
              rows={8}
              value={inputs}
              onChange={(event) => setInputs(event.target.value)}
            />
          </label>
          <button
            type="button"
            disabled={!recipeId || inputs.trim().length === 0}
            onClick={() => void submitBatch({
              recipe_id: recipeId,
              inputs: inputs.split(/\r?\n/).map((item) => item.trim()).filter(Boolean),
            }).then(() => setMessage('批次已提交')).catch((error: unknown) => {
              setMessage(error instanceof Error ? error.message : String(error));
            })}
          >
            提交批次
          </button>
          <p className="status" role="status">{message}</p>
        </div>
        <div className="side-column">
          <RecipePanel recipes={recipes} onApply={setRecipeId} />
          <JobPanel jobs={jobs} onCancel={(id) => void cancel(id)} />
        </div>
      </div>
    </section>
  );
}
